// A short name typed in place, for a point worth keeping.

import { useState } from "react";

export function NameField({
  initial = "",
  placeholder,
  onDone,
  onCancel,
}: {
  initial?: string;
  placeholder: string;
  onDone: (name: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(initial);
  return (
    <form
      className="row"
      onSubmit={(event) => {
        event.preventDefault();
        onDone(name);
      }}
    >
      <input
        autoFocus
        value={name}
        maxLength={100}
        placeholder={placeholder}
        onChange={(event) => {
          setName(event.target.value);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            onCancel();
          }
        }}
      />
      <button type="submit" disabled={name.trim() === ""}>
        Keep
      </button>
      <button type="button" onClick={onCancel}>
        Cancel
      </button>
    </form>
  );
}
