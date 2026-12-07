// Draws what markdown.ts reads, as React elements: an agent's text can never become markup.

import { memo } from "react";
import { parse, type Inline } from "./markdown.ts";

function Inlines({ parts }: { parts: readonly Inline[] }) {
  return (
    <>
      {parts.map((part, index) => {
        switch (part.type) {
          case "text":
            return part.text;
          case "code":
            return <code key={index}>{part.text}</code>;
          case "strong":
            return (
              <strong key={index}>
                <Inlines parts={part.children} />
              </strong>
            );
          case "em":
            return (
              <em key={index}>
                <Inlines parts={part.children} />
              </em>
            );
          case "link":
            // Shown, not followed: the page opens nothing but previews and pull requests.
            return (
              <span key={index} className="link" title={part.href}>
                <Inlines parts={part.children} />
              </span>
            );
        }
      })}
    </>
  );
}

/** One piece of an agent's text. Redrawn only when its text changes, as more streams in. */
export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="markdown">
      {parse(text).map((block, index) => {
        switch (block.type) {
          case "paragraph":
            return (
              <p key={index}>
                <Inlines parts={block.children} />
              </p>
            );
          case "heading":
            return (
              <p
                key={index}
                className={`h h${String(Math.min(block.level, 3))}`}
              >
                <Inlines parts={block.children} />
              </p>
            );
          case "list": {
            const items = block.items.map((item, at) => (
              <li key={at}>
                <Inlines parts={item} />
              </li>
            ));
            return block.ordered ? (
              <ol key={index}>{items}</ol>
            ) : (
              <ul key={index}>{items}</ul>
            );
          }
          case "quote":
            return (
              <blockquote key={index}>
                <Inlines parts={block.children} />
              </blockquote>
            );
          case "code":
            return (
              <pre key={index} className="code-block">
                <code>{block.text}</code>
              </pre>
            );
          case "rule":
            return <hr key={index} />;
        }
      })}
    </div>
  );
});
