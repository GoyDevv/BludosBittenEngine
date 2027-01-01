// BludosBittenEngine Docs & MCP Config Generator UI

const DOC_SECTIONS = [
  {
    title: "Types & Variables",
    category: "syntax",
    desc: ".bb is a statically typed bytecode language compiled on-device. Always use f64, i32, bool, or str (never f32 or float).",
    code: `let speed = 6.5;            // immutable f64
let mut hp = 100.0;         // mutable f64
let mut lives: i32 = 3;     // explicit i32
let active = true;          // bool
let label = "HeroCube";     // str`
  },
  {
    title: "Lifecycle & Input Hooks",
    category: "hooks",
    desc: "Define top-level hooks inside any .bb script attached to a scene node. on_fixed_update runs at a deterministic physics step.",
    code: `fn on_start() { log("Scene ready"); }
fn on_once()  { /* runs once before first frame */ }
fn on_update(dt: f64) { /* every render frame */ }
fn on_fixed_update(dt: f64) { /* physics step */ }
fn on_trigger(other: i32) { /* overlap volume */ }
fn on_collision(other: i32) { /* rigid body hit */ }`
  },
  {
    title: "Transform & Hierarchy",
    category: "transform",
    desc: "Move, rotate, scale, look-at, spawn primitives, clone, or destroy nodes in realtime.",
    code: `let me = get_self_id();
set_pos("HeroCube", 0.0, 1.5, 0.0);
move("HeroCube", 0.0, 0.0, -dt * 4.0);
rotate("HeroCube", 0.0, dt * 1.5, 0.0);
look_at("Camera3D", "HeroCube");
spawn_primitive("cube", 2.0, 1.0, 0.0, 1.0, 1.0, 1.0);`
  },
  {
    title: "Physics & Raycasts",
    category: "physics",
    desc: "Drive kinematic controllers with move_and_slide, apply impulses, cast rays, or trigger radial physics explosions.",
    code: `move_and_slide(vx, vy, vz);
if is_on_floor() {
    apply_impulse("Player", 0.0, 7.5, 0.0);
}
let hit_dist = raycast_dist(0.0, 1.6, 0.0, 0.0, 0.0, -1.0, 40.0);
physics_explosion(0.0, 1.0, 0.0, 8.0, 25.0);`
  },
  {
    title: "Materials & Realtime Voxel GI",
    category: "lighting",
    desc: "Control PBR roughness/metallic, emissive light-bounce injection, dynamic lights, and volumetric fog from .bb scripts.",
    code: `set_material_color("Wall", 0.85, 0.85, 0.88);
set_material_pbr("Wall", 0.25, 0.15);
set_emissive("Beacon", 1.0, 0.92, 0.8, 3.2);
set_light_enabled("Flashlight", true);
set_light_intensity("Flashlight", 4.5);
set_fog(true, 0.03, 0.04, 0.05, 0.04);`
  },
  {
    title: "UI, HUD & Animations",
    category: "ui",
    desc: "Update Canvas UI text/progress bars and trigger smooth tweens or keyframe clips directly from scripts.",
    code: `set_ui_text("HudScore", "SCORE 1200");
set_ui_progress("HealthBar", hp / 100.0);
tween_pos("Door", 0.0, 3.2, 0.0, 0.65);
play_anim("Hero", "Run");
play_ui_anim("DamageFlash", "FadeOut");`
  }
];

document.addEventListener("DOMContentLoaded", () => {
  // 1. Playground setup
  const canvas = document.getElementById("bb-canvas");
  const consoleEl = document.getElementById("bb-console");
  const validatorEl = document.getElementById("bb-validator");
  const editor = document.getElementById("bb-editor");
  const presetSelect = document.getElementById("bb-preset");
  const runBtn = document.getElementById("bb-run");
  const pauseBtn = document.getElementById("bb-pause");
  const resetBtn = document.getElementById("bb-reset");

  const pg = new window.BbPlayground(canvas, consoleEl, validatorEl);

  Object.entries(window.BB_PRESETS).forEach(([key, item]) => {
    const opt = document.createElement("option");
    opt.value = key;
    opt.textContent = item.name;
    presetSelect.appendChild(opt);
  });

  const loadPreset = (key) => {
    const p = window.BB_PRESETS[key] || window.BB_PRESETS.orbit;
    editor.value = p.code;
    pg.running = true;
    pauseBtn.textContent = "Pause";
    pg.loadCode(editor.value);
  };

  presetSelect.addEventListener("change", () => loadPreset(presetSelect.value));
  runBtn.addEventListener("click", () => {
    pg.running = true;
    pauseBtn.textContent = "Pause";
    pg.loadCode(editor.value);
  });
  pauseBtn.addEventListener("click", () => {
    pg.running = !pg.running;
    pauseBtn.textContent = pg.running ? "Pause" : "Resume";
  });
  resetBtn.addEventListener("click", () => loadPreset(presetSelect.value));

  let debounce;
  editor.addEventListener("input", () => {
    clearTimeout(debounce);
    debounce = setTimeout(() => pg.loadCode(editor.value), 420);
  });

  loadPreset("orbit");

  // 2. Docs filter & render
  const docsGrid = document.getElementById("docs-grid");
  const docsSearch = document.getElementById("docs-search");
  const filterChips = document.querySelectorAll(".chip[data-cat]");
  let activeCat = "all";

  const renderDocs = () => {
    const q = docsSearch.value.trim().toLowerCase();
    docsGrid.innerHTML = "";
    const filtered = DOC_SECTIONS.filter((d) => {
      const catOk = activeCat === "all" || d.category === activeCat;
      const textOk =
        !q ||
        d.title.toLowerCase().includes(q) ||
        d.desc.toLowerCase().includes(q) ||
        d.code.toLowerCase().includes(q);
      return catOk && textOk;
    });

    filtered.forEach((d) => {
      const card = document.createElement("article");
      card.className = "doc-card";
      card.innerHTML = `
        <div class="doc-card-head">
          <h3>${d.title}</h3>
          <span class="doc-cat">${d.category}</span>
        </div>
        <p>${d.desc}</p>
        <pre class="code-block"></pre>
      `;
      card.querySelector("pre").textContent = d.code;
      docsGrid.appendChild(card);
    });
  };

  filterChips.forEach((chip) => {
    chip.addEventListener("click", () => {
      filterChips.forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
      activeCat = chip.dataset.cat;
      renderDocs();
    });
  });
  docsSearch.addEventListener("input", renderDocs);
  renderDocs();

  // 3. MCP Config Generator
  const mcpUrlInput = document.getElementById("mcp-url-input");
  const mcpConfigOut = document.getElementById("mcp-config-out");
  const mcpCopyBtn = document.getElementById("mcp-copy-btn");
  const mcpTabs = document.querySelectorAll(".chip[data-client]");
  let activeClient = "claude";

  const extractToken = (url) => {
    try {
      const u = new URL(url);
      return u.searchParams.get("token") || "YOUR_DEVICE_TOKEN";
    } catch {
      return "YOUR_DEVICE_TOKEN";
    }
  };

  const renderMcpConfig = () => {
    const raw =
      mcpUrlInput.value.trim() ||
      "https://bbe-mcp-relay.your-account.workers.dev/mcp/bbe-20accdc64e50?token=YOUR_TOKEN";
    const token = extractToken(raw);
    let out = "";
    if (activeClient === "claude") {
      out = JSON.stringify(
        {
          mcpServers: {
            "bludos-bitten-engine": {
              type: "http",
              url: raw,
              headers: { Authorization: `Bearer ${token}` }
            }
          }
        },
        null,
        2
      );
    } else if (activeClient === "cursor") {
      out = JSON.stringify(
        {
          mcpServers: {
            "bludos-bitten-engine": {
              url: raw,
              headers: { Authorization: `Bearer ${token}` }
            }
          }
        },
        null,
        2
      );
    } else if (activeClient === "gemini") {
      out = JSON.stringify(
        {
          mcpServers: {
            "bludos-bitten-engine": {
              httpUrl: raw,
              headers: { Authorization: `Bearer ${token}` }
            }
          }
        },
        null,
        2
      );
    } else {
      out = `curl -sS -X POST "${raw}" \\\n  -H "Content-Type: application/json" \\\n  -H "Authorization: Bearer ${token}" \\\n  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}'`;
    }
    mcpConfigOut.textContent = out;
  };

  mcpTabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      mcpTabs.forEach((t) => t.classList.remove("active"));
      tab.classList.add("active");
      activeClient = tab.dataset.client;
      renderMcpConfig();
    });
  });
  mcpUrlInput.addEventListener("input", renderMcpConfig);
  mcpCopyBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(mcpConfigOut.textContent);
      mcpCopyBtn.textContent = "Copied";
      setTimeout(() => (mcpCopyBtn.textContent = "Copy Config"), 1400);
    } catch {
      mcpCopyBtn.textContent = "Select & Copy";
    }
  });
  renderMcpConfig();
});
