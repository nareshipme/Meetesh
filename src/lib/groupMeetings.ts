import type { Meeting, MeetingFacets } from "../api";

/** What the meeting list can be grouped by. Label, track and speaker put a meeting under each one it has. */
export type GroupBy = "date" | "category" | "label" | "track" | "speaker" | "starred" | "none";
export const GROUP_OPTIONS: { value: GroupBy; label: string }[] = [
  { value: "date", label: "date" },
  { value: "category", label: "category" },
  { value: "label", label: "label" },
  { value: "track", label: "thread" },
  { value: "speaker", label: "speaker" },
  { value: "starred", label: "starred" },
  { value: "none", label: "nothing" },
];

export interface MeetingGroup {
  key: string;
  label: string;
  items: Meeting[];
  /** The same meetings grouped again by the second choice ("then by"). */
  sub?: MeetingGroup[];
}

export const STARTER_CATEGORIES = ["Stand-up", "1:1", "Planning", "Review", "Customer", "Interview", "Other"];

function startOfDay(t: number): number {
  const d = new Date(t);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** 00:00 `n` days before the day that starts at `start`. By the calendar: a day has 23 or 25 hours when the clocks change. */
function daysBefore(start: number, n: number): number {
  const d = new Date(start);
  d.setDate(d.getDate() - n);
  return d.getTime();
}

/** Monday 00:00 of the week that contains `t`. */
function startOfWeek(t: number): number {
  const day = startOfDay(t);
  return daysBefore(day, (new Date(day).getDay() + 6) % 7);
}

/** Which date section a meeting belongs to: Today, Yesterday, This week, Last week, then its month. */
export function dateBucket(createdSecs: number, nowMs: number): { key: string; label: string } {
  const t = createdSecs * 1000;
  const today = startOfDay(nowMs);
  if (t >= today) return { key: "today", label: "Today" };
  if (t >= daysBefore(today, 1)) return { key: "yesterday", label: "Yesterday" };
  const week = startOfWeek(nowMs);
  if (t >= week) return { key: "week", label: "This week" };
  if (t >= daysBefore(week, 7)) return { key: "lastweek", label: "Last week" };
  const d = new Date(t);
  return { key: `m${d.getFullYear()}-${d.getMonth()}`, label: d.toLocaleDateString(undefined, { month: "long", year: "numeric" }) };
}

type Facets = Map<number, MeetingFacets>;

/** The groups one meeting belongs to for this choice (one, or several for label, track and speaker). */
function keysFor(m: Meeting, by: GroupBy, nowMs: number, facets: Facets): { key: string; label: string }[] {
  switch (by) {
    case "date":
      return [dateBucket(m.created_at, nowMs)];
    case "category":
      return [{ key: m.category ? `c:${m.category}` : "c:", label: m.category || "No category" }];
    case "label":
      return m.labels.length > 0 ? m.labels.map((l) => ({ key: `l:${l}`, label: l })) : [{ key: "l:", label: "No label" }];
    case "track": {
      const t = facets.get(m.id)?.tracks ?? [];
      return t.length > 0 ? t.map((n) => ({ key: `t:${n}`, label: n })) : [{ key: "t:", label: "No thread" }];
    }
    case "speaker": {
      const s = facets.get(m.id)?.speakers ?? [];
      return s.length > 0 ? s.map((n) => ({ key: `s:${n}`, label: n })) : [{ key: "s:", label: "No named speaker" }];
    }
    case "starred":
      return m.starred ? [{ key: "star:1", label: "★ Starred" }] : [{ key: "star:0", label: "Not starred" }];
    default:
      return [{ key: "all", label: "" }];
  }
}

/** Where a group goes in the list: the empty ("No ...") group last; categories in their usual order; starred first; dates as they come. */
function rank(g: MeetingGroup, by: GroupBy, index: number): number {
  if (by === "date") return index;
  if (by === "starred") return g.key === "star:1" ? 0 : 1;
  if (g.key.endsWith(":") && g.key !== "all") return 1_000_000;
  if (by === "category") {
    const i = STARTER_CATEGORIES.indexOf(g.label);
    return i >= 0 ? i : 100;
  }
  return 0;
}

/**
 * Meetings (newest first) as sections by one choice, optionally split again by a second ("then by").
 * Empty sections are left out; inside a section the order stays newest first.
 */
export function groupMeetings(meetings: Meeting[], by: GroupBy, nowMs: number = Date.now(), facets: Facets = new Map(), then: GroupBy = "none"): MeetingGroup[] {
  const sorted = [...meetings].sort((a, b) => b.created_at - a.created_at || b.id - a.id);
  if (by === "none") return [{ key: "all", label: "", items: sorted }];
  const groups: MeetingGroup[] = [];
  const at = new Map<string, MeetingGroup>();
  for (const m of sorted) {
    for (const k of keysFor(m, by, nowMs, facets)) {
      let g = at.get(k.key);
      if (!g) {
        g = { key: k.key, label: k.label, items: [] };
        at.set(k.key, g);
        groups.push(g);
      }
      g.items.push(m);
    }
  }
  if (then !== "none" && then !== by) {
    for (const g of groups) g.sub = groupMeetings(g.items, then, nowMs, facets, "none").map((s) => ({ ...s, key: `${g.key}|${s.key}` }));
  }
  const order = new Map(groups.map((g, i) => [g, i]));
  return groups.sort((a, b) => rank(a, by, order.get(a)!) - rank(b, by, order.get(b)!) || a.label.localeCompare(b.label));
}
