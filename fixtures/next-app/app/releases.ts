// Server-only data access. The token is read from the server environment and never reaches the page.

export interface Release {
  version: string;
  date: string;
  summary: string;
}

export async function getReleases(): Promise<Release[]> {
  const token = process.env.API_TOKEN;
  // A real project would call an API with the token here.
  void token;
  return [
    {
      version: "2.4.0",
      date: "2026-11-28",
      summary: "Faster search and a new filter bar.",
    },
    {
      version: "2.3.1",
      date: "2026-11-14",
      summary: "Fixes for keyboard navigation.",
    },
    {
      version: "2.3.0",
      date: "2026-11-02",
      summary: "Dark mode and saved views.",
    },
  ];
}
