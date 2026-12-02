"use client";

import { useState } from "react";
import styles from "./SubscribeButton.module.css";

export function SubscribeButton() {
  const [subscribed, setSubscribed] = useState(false);
  return (
    <button
      type="button"
      className={
        subscribed ? `${styles.button} ${styles.subscribed}` : styles.button
      }
      onClick={() => {
        setSubscribed(!subscribed);
      }}
    >
      {subscribed ? "Subscribed" : "Subscribe to updates"}
    </button>
  );
}
