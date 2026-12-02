import { stats } from "./api.ts";
import { Header } from "./components/Header.tsx";
import { StatCard } from "./components/StatCard.tsx";
import { Toggle } from "./components/Toggle.tsx";
import "./App.css";

export default function App() {
  return (
    <>
      <Header />
      <main className="app">
        <section className="app-stats">
          {stats.map((stat) => (
            <StatCard key={stat.label} stat={stat} />
          ))}
        </section>
        <Toggle label="Show archived projects" />
      </main>
    </>
  );
}
