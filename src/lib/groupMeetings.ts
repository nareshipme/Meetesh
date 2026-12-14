import type { Meeting } from "../api";

export type GroupBy = "date" | "category" | "none";
export interface MeetingGroup {
  key: string;
  label: string;
  items: Meeting[];
}

export const STARTER_CATEGORIES = ["Stand-up", "1:1", "Planning", "Review", "Customer", "Interview", "Other"];

const DAY = 86_400_000;

function startOfDay(t: number): number {
  const d = new Date(t);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** Monday 00:00 of the week that contains `t`. */
function startOfWeek(t: number): number {
  const d = new Date(startOfDay(t));
  const back = (d.getDay() + 6) % 7;
  return d.getTime() - back * DAY;
}

/** Which date section a meeting belongs to: Today, Yesterday, This week, Last week, then its month. */
export function dateBucket(createdSecs: number, nowMs: number): { key: string; label: string } {
  const t = createdSecs * 1000;
  const today = startOfDay(nowMs);
  if (t >= today) return { key: "today", label: "Today" };
  if (t >= today - DAY) return { key: "yesterday", label: "Yesterday" };
  const week = startOfWeek(nowMs);
  if (t >= week) return { key: "week", label: "This week" };
  if (t >= week - 7 * DAY) return { key: "lastweek", label: "Last week" };
  const d = new Date(t);
  return { key: `m${d.getFullYear()}-${d.getMonth()}`, label: d.toLocaleDateString(undefined, { month: "long", year: "numeric" }) };
}

/** Meetings (newest first) as sections. Empty sections are left out; the order inside a section stays newest first. */
export function groupMeetings(meetings: Meeting[], by: GroupBy, nowMs: number = Date.now()): MeetingGroup[] {
  const sorted = [...meetings].sort((a, b) => b.created_at - a.created_at || b.id - a.id);
  if (by === "none") return [{ key: "all", label: "", items: sorted }];
  const groups: MeetingGroup[] = [];
  const at = new Map<string, MeetingGroup>();
  const put = (key: string, label: string, m: Meeting) => {
    let g = at.get(key);
    if (!g) {
      g = { key, label, items: [] };
      at.set(key, g);
      groups.push(g);
    }
    g.items.push(m);
  };
  if (by === "date") {
    for (const m of sorted) {
      const b = dateBucket(m.created_at, nowMs);
      put(b.key, b.label, m);
    }
    return groups;
  }
  // category: starters first, then the person's own, then "No category"
  for (const m of sorted) put(m.category ? `c:${m.category}` : "c:", m.category || "No category", m);
  const rank = (g: MeetingGroup) => {
    if (g.key === "c:") return 1000;
    const i = STARTER_CATEGORIES.indexOf(g.label);
    return i >= 0 ? i : 100;
  };
  return groups.sort((a, b) => rank(a) - rank(b) || a.label.localeCompare(b.label));
}
