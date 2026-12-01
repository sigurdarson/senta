// A route handler, so the fixture has server code that runs per request.
export function GET() {
  return Response.json({ ok: true });
}
