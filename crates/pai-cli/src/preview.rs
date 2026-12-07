use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use pai_format::PaiFile;

/// Generate a self-contained HTML5 Desktop Dock Test Harness that embeds the `.pai` binary
/// and decodes it in pure JavaScript according to the `.pai` v1 specification.
pub fn render_preview_html(pai: &PaiFile, raw_bytes: &[u8]) -> String {
    let b64 = STANDARD.encode(raw_bytes);
    let title = pai
        .manifest
        .name
        .as_deref()
        .unwrap_or("Program Animated Icon");

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{title} — .pai Desktop Dock Test Harness</title>
<style>
  :root {{
    --bg: #0b0f1a;
    --panel: rgba(20, 27, 45, 0.78);
    --border: rgba(255, 255, 255, 0.12);
    --text: #e8eefc;
    --muted: #93a4c7;
    --accent: #38bdf8;
    --accent2: #a855f7;
  }}
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0;
    min-height: 100vh;
    font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", Inter, system-ui, sans-serif;
    color: var(--text);
    background:
      radial-gradient(circle at 20% 15%, rgba(56, 189, 248, 0.18), transparent 40%),
      radial-gradient(circle at 80% 80%, rgba(168, 85, 247, 0.18), transparent 42%),
      var(--bg);
    padding: 28px;
  }}
  .wrap {{ max-width: 1080px; margin: 0 auto; display: grid; gap: 20px; }}
  header {{ display: flex; justify-content: space-between; align-items: baseline; flex-wrap: wrap; gap: 12px; }}
  h1 {{ margin: 0; font-size: 22px; font-weight: 650; letter-spacing: -0.02em; }}
  .badge {{ font-size: 12px; color: var(--accent); background: rgba(56,189,248,0.12); border: 1px solid rgba(56,189,248,0.3); padding: 4px 10px; border-radius: 999px; }}
  .card {{
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 16px;
    padding: 20px;
    backdrop-filter: blur(16px);
  }}
  .dock-stage {{
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 24px;
    padding: 28px 16px;
  }}
  .dock {{
    display: flex;
    align-items: flex-end;
    gap: 18px;
    padding: 14px 24px;
    border-radius: 24px;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid rgba(255, 255, 255, 0.18);
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.45);
  }}
  .icon-slot {{
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    transition: transform 0.18s ease;
  }}
  .icon-slot:hover {{ transform: translateY(-6px) scale(1.06); }}
  .icon-slot canvas {{
    border-radius: 22%;
    box-shadow: 0 8px 20px rgba(0,0,0,0.45);
    background: rgba(255,255,255,0.03);
  }}
  .icon-label {{ font-size: 11px; color: var(--muted); font-variant-numeric: tabular-nums; }}
  .controls {{
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
    justify-content: center;
  }}
  button, select {{
    background: rgba(255,255,255,0.07);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 8px 14px;
    font-size: 13px;
    cursor: pointer;
  }}
  button.active {{
    background: rgba(56, 189, 248, 0.22);
    border-color: var(--accent);
    color: #fff;
  }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 14px; }}
  .metric {{ background: rgba(255,255,255,0.04); border: 1px solid var(--border); border-radius: 12px; padding: 14px; }}
  .metric .k {{ font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }}
  .metric .v {{ font-size: 20px; font-weight: 650; margin-top: 6px; font-variant-numeric: tabular-nums; }}
  pre {{
    margin: 0;
    overflow: auto;
    font-size: 12px;
    line-height: 1.5;
    color: #c7d6f5;
    background: rgba(0,0,0,0.32);
    padding: 14px;
    border-radius: 12px;
    border: 1px solid var(--border);
  }}
</style>
</head>
<body>
<div class="wrap">
  <header>
    <h1>{title}</h1>
    <span class="badge">.pai v1 Live Desktop Dock Test Harness</span>
  </header>

  <section class="card dock-stage">
    <div class="dock" id="dock">
      <div class="icon-slot" data-size="48"><canvas width="48" height="48"></canvas><span class="icon-label">48px</span></div>
      <div class="icon-slot" data-size="64"><canvas width="64" height="64"></canvas><span class="icon-label">64px</span></div>
      <div class="icon-slot" data-size="96"><canvas width="96" height="96"></canvas><span class="icon-label">96px</span></div>
      <div class="icon-slot" data-size="128"><canvas width="128" height="128"></canvas><span class="icon-label">128px</span></div>
      <div class="icon-slot" data-size="256"><canvas width="256" height="256"></canvas><span class="icon-label">256px</span></div>
    </div>

    <div class="controls">
      <button id="btnVisible" class="active">Visible: ON</button>
      <button id="btnFocused" class="active">Focused: ON</button>
      <button id="btnFallback">Mode: Animated</button>
      <select id="stateSelect"></select>
    </div>
  </section>

  <section class="grid">
    <div class="metric"><div class="k">Effective FPS</div><div class="v" id="mFps">—</div></div>
    <div class="metric"><div class="k">Current Frame</div><div class="v" id="mFrame">—</div></div>
    <div class="metric"><div class="k">File Size / Codec</div><div class="v" id="mSize">—</div></div>
    <div class="metric"><div class="k">Decoded RGBA RAM</div><div class="v" id="mRam">—</div></div>
  </section>

  <section class="card">
    <div style="font-size: 13px; color: var(--muted); margin-bottom: 10px;">Parsed Header &amp; Manifest (<code>pai.manifest.v1</code>)</div>
    <pre id="manifestOut">Decoding .pai binary...</pre>
  </section>
</div>

<script>
const PAI_B64 = "{b64}";

function b64ToBytes(b64) {{
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}}

async function decodePai(bytes) {{
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const magic = String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3]);
  if (magic !== "PAI\0") throw new Error("Invalid .pai magic");

  const versionMajor = dv.getUint16(4, true);
  const versionMinor = dv.getUint16(6, true);
  const flags = dv.getUint32(8, true);
  const manifestLen = Number(dv.getBigUint64(12, true));
  const fallbackLen = Number(dv.getBigUint64(20, true));
  const codec = dv.getUint32(28, true);

  const manifestBytes = bytes.slice(32, 32 + manifestLen);
  const manifest = JSON.parse(new TextDecoder().decode(manifestBytes));

  let fallbackBitmap = null;
  if (fallbackLen > 0) {{
    const fbBytes = bytes.slice(32 + manifestLen, 32 + manifestLen + fallbackLen);
    fallbackBitmap = await createImageBitmap(new Blob([fbBytes], {{ type: "image/png" }}));
  }}

  const payload = bytes.slice(32 + manifestLen + fallbackLen);
  const frames = [];

  if (codec === 2) {{
    const pdv = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
    const count = pdv.getUint32(0, true);
    let off = 4;
    for (let i = 0; i < count; i++) {{
      const len = pdv.getUint32(off, true);
      off += 4;
      const slice = payload.slice(off, off + len);
      off += len;
      frames.push(await createImageBitmap(new Blob([slice], {{ type: "image/png" }})));
    }}
  }} else if (codec === 3) {{
    const pdv = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
    const count = pdv.getUint32(0, true);
    const frameBytes = manifest.width * manifest.height * 4;
    let off = 4;
    for (let i = 0; i < count; i++) {{
      const clamped = new Uint8ClampedArray(payload.slice(off, off + frameBytes));
      off += frameBytes;
      const imgData = new ImageData(clamped, manifest.width, manifest.height);
      frames.push(await createImageBitmap(imgData));
    }}
  }} else {{
    throw new Error("Codec " + codec + " preview not implemented in JS harness");
  }}

  return {{
    header: {{ versionMajor, versionMinor, flags, manifestLen, fallbackLen, codec }},
    manifest,
    fallbackBitmap,
    frames,
    totalBytes: bytes.length
  }};
}}

(async () => {{
  const pai = await decodePai(b64ToBytes(PAI_B64));
  const codecNames = {{ 1: "WebP", 2: "PNG Seq", 3: "Raw RGBA8" }};
  document.getElementById("mSize").textContent =
    (pai.totalBytes / 1024).toFixed(1) + " KB · " + (codecNames[pai.header.codec] || pai.header.codec);
  const ramBytes = pai.frames.length * pai.manifest.width * pai.manifest.height * 4;
  document.getElementById("mRam").textContent = (ramBytes / (1024 * 1024)).toFixed(2) + " MB";
  document.getElementById("manifestOut").textContent = JSON.stringify({{
    header: pai.header,
    frame_count: pai.frames.length,
    manifest: pai.manifest
  }}, null, 2);

  const stateSelect = document.getElementById("stateSelect");
  const optAll = document.createElement("option");
  optAll.value = "";
  optAll.textContent = "State: Full Range";
  stateSelect.appendChild(optAll);
  if (pai.manifest.states) {{
    for (const key of Object.keys(pai.manifest.states)) {{
      const opt = document.createElement("option");
      opt.value = key;
      opt.textContent = "State: " + key;
      stateSelect.appendChild(opt);
    }}
  }}

  let visible = true, focused = true, hovered = false, showFallback = false;
  let manualState = "";
  let frameIdx = 0, dir = 1, acc = 0, lastTs = performance.now();

  const slots = Array.from(document.querySelectorAll(".icon-slot"));
  const contexts = slots.map(s => s.querySelector("canvas").getContext("2d"));
  slots.forEach(s => {{
    s.addEventListener("mouseenter", () => {{ hovered = true; }});
    s.addEventListener("mouseleave", () => {{ hovered = false; }});
  }});

  document.getElementById("btnVisible").onclick = e => {{
    visible = !visible;
    e.target.classList.toggle("active", visible);
    e.target.textContent = "Visible: " + (visible ? "ON" : "OFF (0 FPS)");
  }};
  document.getElementById("btnFocused").onclick = e => {{
    focused = !focused;
    e.target.classList.toggle("active", focused);
    e.target.textContent = "Focused: " + (focused ? "ON" : "OFF");
  }};
  document.getElementById("btnFallback").onclick = e => {{
    showFallback = !showFallback;
    e.target.classList.toggle("active", showFallback);
    e.target.textContent = showFallback ? "Mode: Fallback PNG" : "Mode: Animated";
  }};
  stateSelect.onchange = e => {{ manualState = e.target.value; }};

  function getActiveRangeAndFps() {{
    const states = pai.manifest.states || {{}};
    let stName = manualState;
    if (!stName) {{
      if (hovered && states.hover) stName = "hover";
      else if (!hovered && states.idle) stName = "idle";
    }}
    if (stName && states[stName]) {{
      const st = states[stName];
      return {{
        start: st.start_frame,
        end: Math.min(st.end_frame, pai.frames.length - 1),
        fps: st.fps || pai.manifest.fps
      }};
    }}
    return {{ start: 0, end: pai.frames.length - 1, fps: pai.manifest.fps }};
  }}

  function shouldAnimate() {{
    if (showFallback) return false;
    const pb = pai.manifest.playback || {{}};
    const pauseHidden = pb.pause_when_hidden !== undefined ? pb.pause_when_hidden : true;
    const pauseUnfocused = pb.pause_when_unfocused || false;
    const trigger = pb.trigger || "always";
    if (pauseHidden && !visible) return false;
    if (pauseUnfocused && !focused) return false;
    if (trigger === "hover") return hovered;
    if (trigger === "focus") return focused;
    if (trigger === "hover-or-focus") return hovered || focused;
    return true;
  }}

  function tick(ts) {{
    const dt = (ts - lastTs) / 1000;
    lastTs = ts;
    const {{ start, end, fps }} = getActiveRangeAndFps();
    const active = shouldAnimate();
    const effFps = active ? fps : 0;

    if (frameIdx < start || frameIdx > end) frameIdx = start;

    if (active && end > start) {{
      acc += dt;
      const step = 1 / fps;
      const mode = (pai.manifest.loop && pai.manifest.loop.mode) || "loop";
      while (acc >= step) {{
        acc -= step;
        if (mode === "once") {{
          if (frameIdx < end) frameIdx++;
        }} else if (mode === "ping-pong") {{
          frameIdx += dir;
          if (frameIdx >= end) {{ frameIdx = end; dir = -1; }}
          else if (frameIdx <= start) {{ frameIdx = start; dir = 1; }}
        }} else {{
          frameIdx = frameIdx < end ? frameIdx + 1 : start;
        }}
      }}
    }}

    const bmp = (showFallback && pai.fallbackBitmap) ? pai.fallbackBitmap : pai.frames[frameIdx];
    for (const ctx of contexts) {{
      ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
      if (bmp) ctx.drawImage(bmp, 0, 0, ctx.canvas.width, ctx.canvas.height);
    }}

    document.getElementById("mFps").textContent = effFps.toFixed(1) + " FPS";
    document.getElementById("mFrame").textContent = (frameIdx + 1) + " / " + pai.frames.length;
    requestAnimationFrame(tick);
  }}
  requestAnimationFrame(tick);
}})();
</script>
</body>
</html>
"#
    )
}
