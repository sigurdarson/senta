#!/bin/bash
# Builds and serves A, B, and the combined result of every pair, and captures each at 1280x800.
# Behaviour pairs are also captured just after clicking their control.
set -u
here=$(cd "$(dirname "$0")" && pwd)
W=${TMPDIR%/}/senta-combine
out=$here/shots
mkdir -p "$out"
port=43100
python3 -c "import json; [print(p['id'], p['fixture'], p['aspect']) for p in json.load(open('$here/pairs.json'))]" | while read -r id fx aspect; do
  case $id in
    05) click="text:Archived|text:Up only|text:Hide|.toggle|main button" ;;
    09) click="text:Subscribe|text:Get updates|main button" ;;
    *) click="" ;;
  esac
  for v in a b combined; do
    dir=$W/$id-$v/fixtures/$fx
    port=$((port + 1))
    if [ "$fx" = vite-react ]; then
      (cd "$dir" && pnpm run build >/dev/null 2>&1) || echo "$id-$v: BUILD FAILED"
      cmd=(node node_modules/vite/bin/vite.js preview --host 127.0.0.1 --port $port --strictPort)
    else
      (cd "$dir" && pnpm run build >/dev/null 2>&1) || echo "$id-$v: BUILD FAILED"
      cmd=(node node_modules/next/dist/bin/next start -H 127.0.0.1 -p $port)
    fi
    (cd "$dir" && exec "${cmd[@]}" >/dev/null 2>&1) &
    server=$!
    for _ in $(seq 1 150); do curl -sf -o /dev/null "http://127.0.0.1:$port/" && break; sleep 0.2; done
    "$here/node_modules/.bin/electron" "$here/shot.mjs" "http://127.0.0.1:$port/" "$out/$id-$v.png" ${click:+"$click"} 2>&1 | grep -v -E 'DevTools|^\[' || true
    pkill -P $server 2>/dev/null; kill $server 2>/dev/null; wait $server 2>/dev/null
    lsof -nP -iTCP:$port -sTCP:LISTEN -t 2>/dev/null | xargs kill 2>/dev/null
    echo "$id-$v captured"
  done
done
