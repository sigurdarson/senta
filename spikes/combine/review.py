# Writes the review sheet: one section per pair with intents, pick, screenshots, the combining agent's
# notes, and correct / partly / wrong buttons. Judgements are kept in the page and copied as text.
import html, json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
pairs = json.load(open(os.path.join(here, "pairs.json")))
notes = json.load(open(os.path.join(here, "notes.json")))
shots = os.path.join(here, "shots")
out = sys.argv[1]

def img(name, label):
    path = os.path.join(shots, name)
    if not os.path.exists(path):
        return f'<figure><div class="missing">no screenshot</div><figcaption>{label}</figcaption></figure>'
    return f'<figure><a href="file://{path}" target="_blank"><img src="file://{path}" loading="lazy"></a><figcaption>{label}</figcaption></figure>'

sections = []
for p in pairs:
    i = p["id"]; e = html.escape
    row = [img(f"{i}-a.png", "A"), img(f"{i}-b.png", "B"), img(f"{i}-combined.png", "Combined")]
    clicked = ""
    if p["aspect"] == "behavior":
        clicked = '<div class="row">' + "".join([img(f"{i}-a-clicked.png", "A, after clicking"), img(f"{i}-b-clicked.png", "B, after clicking"), img(f"{i}-combined-clicked.png", "Combined, after clicking")]) + "</div>"
    sections.append(f'''<section data-id="{i}">
  <h2>Pair {i} <span class="tag">{e(p["fixture"])}</span> <span class="tag">{e(p["aspect"])}</span></h2>
  <p><b>A:</b> {e(p["a"])}<br><b>B:</b> {e(p["b"])}</p>
  <p class="pick"><b>Pick:</b> {e(p["pick"])}</p>
  <div class="row">{"".join(row)}</div>{clicked}
  <p class="notes"><b>Combining agent's notes:</b> {e(notes.get(i, ""))}</p>
  <div class="judge">
    <label><input type="radio" name="j{i}" value="correct"> Correct</label>
    <label><input type="radio" name="j{i}" value="partly"> Partly correct</label>
    <label><input type="radio" name="j{i}" value="wrong"> Wrong</label>
    <input type="text" name="n{i}" placeholder="Note (optional): what is off?">
  </div>
</section>''')

page = f'''<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Spike 4 review: combining variations</title>
<style>
body {{ font: 15px/1.5 system-ui, sans-serif; margin: 0 auto; max-width: 1400px; padding: 24px; color: #111; background: #f6f6f4; }}
h1 {{ margin: 0 0 4px; }} .intro {{ color: #555; margin-bottom: 24px; }}
section {{ background: white; border: 1px solid #ddd; border-radius: 10px; padding: 16px 20px; margin-bottom: 20px; }}
h2 {{ margin: 0 0 8px; font-size: 18px; }} .tag {{ font-size: 12px; background: #eee; border-radius: 6px; padding: 2px 8px; font-weight: 500; }}
.pick {{ background: #fff8e1; padding: 8px 12px; border-radius: 6px; }}
.row {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin: 12px 0; }}
figure {{ margin: 0; }} img {{ width: 100%; border: 1px solid #ccc; border-radius: 6px; display: block; }}
figcaption {{ font-size: 13px; color: #555; text-align: center; margin-top: 4px; }}
.missing {{ aspect-ratio: 16/10; display: grid; place-items: center; background: #fafafa; border: 1px dashed #ccc; color: #999; }}
.notes {{ font-size: 14px; color: #333; }} .judge {{ display: flex; gap: 16px; align-items: center; flex-wrap: wrap; }}
.judge input[type=text] {{ flex: 1; min-width: 260px; padding: 6px 8px; border: 1px solid #ccc; border-radius: 6px; }}
#done {{ position: sticky; bottom: 12px; background: #111; color: white; border: 0; border-radius: 8px; padding: 12px 18px; font-size: 15px; cursor: pointer; }}
</style></head><body>
<h1>Spike 4: combining variations</h1>
<p class="intro">For each pair, judge the <b>combined</b> result against the <b>pick</b>: did it take exactly the asked-for part from the other variation, and keep everything else from the base? Click a screenshot to open it full size. Your choices are saved in this page. When done, press the button at the bottom and paste the result into the chat.</p>
{"".join(sections)}
<button id="done">Copy my judgements</button>
<script>
const key = "spike4-judgements";
const saved = JSON.parse(localStorage.getItem(key) || "{{}}");
for (const [name, value] of Object.entries(saved)) {{
  const radio = document.querySelector(`input[name="${{name}}"][value="${{value}}"]`);
  if (radio) radio.checked = true; else {{ const t = document.querySelector(`input[name="${{name}}"]`); if (t) t.value = value; }}
}}
document.addEventListener("input", (event) => {{
  const el = event.target; saved[el.name] = el.value; localStorage.setItem(key, JSON.stringify(saved));
}});
document.getElementById("done").addEventListener("click", async () => {{
  const lines = [...document.querySelectorAll("section")].map((s) => {{
    const id = s.dataset.id; const pick = s.querySelector(`input[name="j${{id}}"]:checked`);
    const note = s.querySelector(`input[name="n${{id}}"]`).value.trim();
    return `${{id}}: ${{pick ? pick.value : "not judged"}}${{note ? " - " + note : ""}}`;
  }});
  await navigator.clipboard.writeText(lines.join("\\n"));
  document.getElementById("done").textContent = "Copied. Paste it into the chat.";
}});
</script></body></html>'''
open(out, "w").write(page)
print(out)
