import assert from "node:assert/strict";
import { afterEach, describe, it } from "node:test";
import type { TrackAction, TranscriptSegment } from "../api";
import { cleanFillers } from "./fillers.ts";
import { errorText, fmtDuration, levelToFraction } from "./format.ts";
import { isMine, isWaitingOn, mineFirst, setMyNames } from "./mine.ts";
import { OTHERS_KEY, speakerKey, who } from "./speakers.ts";

describe("cleanFillers", () => {
  const cases = [
    ["Um, so the the plan is ready", "So the plan is ready"],
    ["The sched- schedule slipped, uh, twice", "The schedule slipped, twice"],
    ["Hmm.", ""],
    // words that only look like a filler, or that belong together, stay
    ["The umbrella term is human error", "The umbrella term is human error"],
    ["A follow-up on the write-up", "A follow-up on the write-up"],
    ["Yes. Yes, ship it", "Yes. Yes, ship it"],
    ["बैठक कल है", "बैठक कल है"],
  ];
  for (const [spoken, shown] of cases) it(spoken, () => assert.equal(cleanFillers(spoken), shown));
});

describe("formatting", () => {
  it("writes durations like a clock", () => {
    assert.deepEqual([0, 52_000, 3_599_999, 3_725_000, -5].map(fmtDuration), ["0:00", "0:52", "59:59", "1:02:05", "0:00"]);
  });
  it("keeps the level meter between empty and full", () => {
    assert.equal(levelToFraction(0), 0);
    assert.equal(levelToFraction(1), 1);
    assert.ok(Math.abs(levelToFraction(0.0178) - 0.5) < 0.05); // normal speech, about -35 dBFS
  });
  it("shows an error without the word Error", () => {
    assert.equal(errorText(new Error("disk is full")), "disk is full");
    assert.equal(errorText("Error: disk is full"), "disk is full");
  });
});

describe("who said it", () => {
  const line = (over: Partial<TranscriptSegment>) => ({ source: "mic", ...over }) as TranscriptSegment;
  it("names the two sides of a call only when both were recorded", () => {
    assert.equal(who(line({}), false), null);
    assert.equal(who(line({}), true), "You");
    assert.equal(who(line({ source: "system" }), true), "Others");
  });
  it("prefers a name, then the speaker's number counted from one", () => {
    assert.equal(who(line({ speaker: 0 }), true), "Speaker 1");
    assert.equal(who(line({ speaker: 0, speaker_name: "Priya" }), true), "Priya");
    assert.equal(who(line({ speaker: 0, speaker_name: "  " }), true), "Speaker 1");
  });
  it("lets Others be renamed but not You", () => {
    assert.equal(speakerKey(line({ source: "system" }), true), OTHERS_KEY);
    assert.equal(speakerKey(line({}), true), null);
    assert.equal(speakerKey(line({ speaker: 0 }), true), 0);
  });
});

describe("whose action it is", () => {
  afterEach(() => setMyNames([]));
  const action = (owner: string, asker = "") => ({ owner, asker }) as TrackAction;
  it("knows the names from the profile, whatever the case", () => {
    assert.equal(isMine(action("Priya")), false);
    setMyNames([" priya ", ""]);
    assert.equal(isMine(action("Priya")), true);
    assert.equal(isMine(action("")), false);
  });
  it("waits on others only for what the person asked someone else", () => {
    assert.equal(isWaitingOn(action("Sam", "You")), true);
    assert.equal(isWaitingOn(action("You", "You")), false);
    assert.equal(isWaitingOn(action("", "You")), false);
  });
  it("puts mine first, then what I wait on, and keeps the order inside", () => {
    const [a, b, c, d] = [action("Sam"), action("Sam", "You"), action("You"), action("Lee")];
    assert.deepEqual(mineFirst([a, b, c, d]), [c, b, a, d]);
  });
});
