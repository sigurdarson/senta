import { useState } from "react";
import "./Toggle.css";

export function Toggle({ label }: { label: string }) {
  const [on, setOn] = useState(false);
  return (
    <button
      type="button"
      className="toggle"
      aria-pressed={on}
      onClick={() => {
        setOn(!on);
      }}
    >
      <span className="toggle-track">
        <span className="toggle-thumb" />
      </span>
      {label}
    </button>
  );
}
