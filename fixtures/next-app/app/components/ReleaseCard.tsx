import type { Release } from "../releases";
import styles from "./ReleaseCard.module.css";

export function ReleaseCard({ release }: { release: Release }) {
  return (
    <article className={styles.card}>
      <span className={styles.meta}>{release.date}</span>
      <h2 className={styles.version}>{release.version}</h2>
      <p>{release.summary}</p>
    </article>
  );
}
