export interface ShanghaiToday {
  year: number;
  month: number;
  day: number;
  iso: string;
  dayNumber: number;
}

export interface ParsedCountdownDate {
  year: number;
  month: number;
  day: number;
  iso: string;
  formatted: string;
  weekday: string;
  dayNumber: number;
}

export interface CountdownEntry {
  title: string;
  date: string;
  formatted: string;
  weekday: string;
  status: 'upcoming' | 'today' | 'past';
  days: number;
  label: string;
  accessible: string;
}

export function shanghaiToday(now?: Date): ShanghaiToday;
export function parseCountdownDate(value?: string | null): ParsedCountdownDate | null;
export function defaultCountdownItems(now?: Date): { title: string; date: string }[];
export function countdownEntries(
  items?: { title?: string; date?: string }[] | null,
  now?: Date,
): CountdownEntry[];
