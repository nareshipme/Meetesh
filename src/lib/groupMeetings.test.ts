import assert from "node:assert/strict";
import { afterEach, beforeEach, describe, it } from "node:test";
import type { Meeting, MeetingFacets } from "../api";
import { dateBucket, groupMeetings } from "./groupMeetings.ts";

let nextId = 1;
function meeting(at: Date, over: Partial<Meeting> = {}): Meeting {
  return {
    id: nextId++,
    title: "",
    created_at: at.getTime() / 1000,
    summary: "",
    title_source: "user",
    summary_model: "",
    transcript_model: "",
    agenda: "",
    status: "stopped",
    duration_ms: 0,
    audio_dir: "",
    has_system_audio: false,
    starred: false,
    category: "",
    labels: [],
    ...over,
  };
}
const bucket = (at: Date, now: Date) => dateBucket(at.getTime() / 1000, now.getTime()).key;

// Dates are local, so each test says where the computer is. New York changes its clocks; India does not.
const zone = process.env.TZ;
afterEach(() => {
  if (zone === undefined) delete process.env.TZ;
  else process.env.TZ = zone;
});

describe("dateBucket", () => {
  it("puts a meeting in the section a person would look in", () => {
    process.env.TZ = "Asia/Kolkata";
    const now = new Date(2026, 11, 30, 10, 0); // a Wednesday
    assert.equal(bucket(new Date(2026, 11, 30, 0, 0), now), "today");
    assert.equal(bucket(new Date(2026, 11, 29, 23, 59), now), "yesterday");
    assert.equal(bucket(new Date(2026, 11, 28, 0, 0), now), "week"); // Monday
    assert.equal(bucket(new Date(2026, 11, 27, 23, 59), now), "lastweek"); // Sunday
    assert.equal(bucket(new Date(2026, 11, 21, 0, 0), now), "lastweek");
    assert.equal(bucket(new Date(2026, 11, 20, 23, 59), now), "m2026-11");
  });

  it("keeps all of yesterday in Yesterday when that day had 25 hours", () => {
    process.env.TZ = "America/New_York"; // clocks went back on Sunday 1 November 2026
    const now = new Date(2026, 10, 2, 9, 0);
    assert.equal(bucket(new Date(2026, 10, 1, 0, 30), now), "yesterday");
    assert.equal(bucket(new Date(2026, 9, 31, 23, 30), now), "lastweek");
  });

  it("does not take the evening before for Yesterday when that day had 23 hours", () => {
    process.env.TZ = "America/New_York"; // clocks went forward on Sunday 8 March 2026
    const now = new Date(2026, 2, 9, 9, 0);
    assert.equal(bucket(new Date(2026, 2, 8, 0, 30), now), "yesterday");
    assert.equal(bucket(new Date(2026, 2, 7, 23, 30), now), "lastweek");
  });

  it("starts the week on Monday also after a clock change", () => {
    process.env.TZ = "America/New_York";
    const now = new Date(2026, 10, 1, 12, 0); // the Sunday the clocks went back; its week began on 26 October
    assert.equal(bucket(new Date(2026, 9, 26, 0, 30), now), "week");
    assert.equal(bucket(new Date(2026, 9, 25, 23, 30), now), "lastweek");
    assert.equal(bucket(new Date(2026, 9, 19, 0, 30), now), "lastweek");
  });
});

describe("groupMeetings", () => {
  beforeEach(() => {
    process.env.TZ = "Asia/Kolkata";
  });
  const now = new Date(2026, 11, 30, 10, 0).getTime();
  const at = (hour: number) => new Date(2026, 11, 30, hour, 0);
  const labels = (groups: { label: string }[]) => groups.map((g) => g.label);

  it("keeps the newest first inside a section", () => {
    const [old, recent] = [meeting(at(7)), meeting(at(9))];
    assert.deepEqual(groupMeetings([old, recent], "date", now)[0].items, [recent, old]);
  });

  it("lists a meeting with two labels under both, and the ones without last", () => {
    const both = meeting(at(9), { labels: ["b", "a"] });
    const none = meeting(at(8));
    const groups = groupMeetings([both, none], "label", now);
    assert.deepEqual(labels(groups), ["a", "b", "No label"]);
    assert.deepEqual(groups[0].items, [both]);
    assert.deepEqual(groups[1].items, [both]);
  });

  it("puts categories in their usual order, then the person's own, then none", () => {
    const list = ["", "Mine", "Customer", "Stand-up"].map((category) => meeting(at(9), { category }));
    assert.deepEqual(labels(groupMeetings(list, "category", now)), ["Stand-up", "Customer", "Mine", "No category"]);
  });

  it("puts starred meetings first", () => {
    assert.deepEqual(labels(groupMeetings([meeting(at(9)), meeting(at(8), { starred: true })], "starred", now)), ["★ Starred", "Not starred"]);
  });

  it("says thread, the word used everywhere else, for meetings in none", () => {
    const filed = meeting(at(9));
    const facets = new Map<number, MeetingFacets>([[filed.id, { meeting_id: filed.id, tracks: ["Acme"], speakers: [] }]]);
    assert.deepEqual(labels(groupMeetings([filed, meeting(at(8))], "track", now, facets)), ["Acme", "No thread"]);
  });

  it("splits a section again by the second choice, with keys of its own", () => {
    const list = [meeting(at(9), { category: "Review", starred: true }), meeting(at(8), { category: "Review" })];
    const [review] = groupMeetings(list, "category", now, new Map(), "starred");
    assert.deepEqual(labels(review.sub!), ["★ Starred", "Not starred"]);
    assert.deepEqual(review.sub!.map((s) => s.key), ["c:Review|star:1", "c:Review|star:0"]);
  });
});
