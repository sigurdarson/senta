import { ReleaseCard } from "./components/ReleaseCard";
import { SubscribeButton } from "./components/SubscribeButton";
import { getReleases } from "./releases";
import styles from "./page.module.css";

export default async function Home() {
  const releases = await getReleases();
  return (
    <main className={styles.page}>
      <h1 className={styles.heading}>
        {process.env.NEXT_PUBLIC_SITE_NAME ?? "Release notes"}
      </h1>
      <SubscribeButton />
      <ul className={styles.list}>
        {releases.map((release) => (
          <li key={release.version}>
            <ReleaseCard release={release} />
          </li>
        ))}
      </ul>
    </main>
  );
}
