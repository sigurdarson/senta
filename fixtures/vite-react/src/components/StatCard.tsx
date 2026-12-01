import type { Stat } from "../api.ts";
import "./StatCard.css";

export function StatCard({ stat }: { stat: Stat }) {
  const direction = stat.change >= 0 ? "up" : "down";
  return (
    <article className="stat-card">
      <span className="stat-card-label">{stat.label}</span>
      <strong className="stat-card-value">{stat.value}</strong>
      <span className={`stat-card-change stat-card-change-${direction}`}>
        {stat.change >= 0 ? "+" : ""}
        {stat.change} this week
      </span>
    </article>
  );
}
