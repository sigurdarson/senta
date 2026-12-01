import { apiUrl } from "../api.ts";
import "./Header.css";

export function Header() {
  return (
    <header className="header">
      <h1 className="header-title">Team dashboard</h1>
      <span className="header-meta">API: {apiUrl}</span>
    </header>
  );
}
