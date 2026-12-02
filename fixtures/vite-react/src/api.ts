// The API address comes from the environment, as it does in most real projects.
export const apiUrl: string =
  import.meta.env.VITE_API_URL ?? "http://localhost:4000";

export interface Stat {
  label: string;
  value: string;
  change: number;
}

export const stats: Stat[] = [
  { label: "Active projects", value: "12", change: 2 },
  { label: "Open reviews", value: "5", change: -1 },
  { label: "Deploys this week", value: "31", change: 8 },
];
