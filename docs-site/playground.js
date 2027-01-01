// BludosBittenEngine Interactive .bb Playground Runtime & Static Validator
// Runs a real subset of .bb syntax & host functions in a 60 FPS 3D canvas preview.

const BB_PRESETS = {
  orbit: {
    name: "Orbiting Monolith",
    code: `// Orbiting Monolith — basic .bb transform & math
let mut t = 0.0;

fn on_start() {
    log("Monolith online.");
    set_material_color("HeroCube", 0.92, 0.92, 0.95);
    set_emissive("HeroCube", 0.4, 0.4, 0.45, 0.6);
}

fn on_update(dt: f64) {
    t = t + dt;
    let x = cos(t * 1.4) * 2.2;
    let z = sin(t * 1.4) * 2.2;
    let y = 1.1 + sin(t * 2.8) * 0.35;
    set_pos("HeroCube", x, y, z);
    rotate("HeroCube", 0.0, dt * 1.8, dt * 0.7);
}`
  },
  beacon: {
    name: "Pulsing Voxel GI Beacon",
    code: `// Realtime Voxel GI Emissive Pulse
let mut phase = 0.0;

fn on_start() {
    log("GI Beacon armed.");
    set_pos("HeroCube", 0.0, 1.35, 0.0);
    set_scale("HeroCube", 1.15, 1.15, 1.15);
}

fn on_update(dt: f64) {
    phase = phase + dt * 2.4;
    let pulse = 0.5 + 0.5 * sin(phase);
    let intensity = 0.25 + pulse * 2.8;
    set_emissive("HeroCube", 1.0, 0.96, 0.90, intensity);
    set_light_intensity("KeyLight", intensity);
    rotate("HeroCube", dt * 0.5, dt * 1.1, 0.0);
}`
  },
  bounce: {
    name: "Physics Gravity & Bounce",
    code: `// Simple vertical physics bounce with squash & stretch
let mut y = 3.2;
let mut vy = 0.0;
let gravity = -12.0;

fn on_start() {
    log("Physics drop started.");
    set_material_color("HeroCube", 0.88, 0.88, 0.92);
}

fn on_update(dt: f64) {
    vy = vy + gravity * dt;
    y = y + vy * dt;
    if y < 0.65 {
        y = 0.65;
        vy = abs(vy) * 0.78;
        if vy < 0.9 {
            vy = 6.2;
            log("Impulse jump!");
        }
    }
    set_pos("HeroCube", 0.0, y, 0.0);
    rotate("HeroCube", 0.0, dt * 1.2, 0.0);
}`
  },
  horror: {
    name: "Horror Corridor Flicker",
    code: `// Procedural Horror Light Flicker (for dark GI scenes)
let mut timer = 0.0;
let mut on = true;

fn on_start() {
    log("Hallway fixture unstable...");
    set_pos("HeroCube", 0.0, 2.0, 0.0);
    set_scale("HeroCube", 1.8, 0.22, 0.45);
}

fn on_update(dt: f64) {
    timer = timer + dt;
    let wave = sin(timer * 19.0) * sin(timer * 7.3);
    if wave > 0.25 {
        set_light_intensity("KeyLight", 2.6);
        set_emissive("HeroCube", 0.95, 0.97, 1.0, 2.4);
    } else {
        set_light_intensity("KeyLight", 0.08);
        set_emissive("HeroCube", 0.25, 0.26, 0.30, 0.1);
    }
}`
  },
  spawn: {
    name: "Procedural Pillar Ring",
    code: `// Spawn primitives around the arena in on_start()
let mut spin = 0.0;

fn on_start() {
    log("Spawning 6 monolith pillars...");
    set_pos("HeroCube", 0.0, 1.1, 0.0);
    set_emissive("HeroCube", 1.0, 1.0, 1.0, 1.4);
    for i in 0..6 {
        let ang = i * 1.0472;
        let px = cos(ang) * 2.9;
        let pz = sin(ang) * 2.9;
        spawn_primitive("cube", px, 0.9, pz, 0.45, 1.8, 0.45);
    }
}

fn on_update(dt: f64) {
    spin = spin + dt;
    rotate("HeroCube", dt * 0.8, dt * 1.4, 0.0);
    set_pos("HeroCube", 0.0, 1.1 + sin(spin * 2.0) * 0.25, 0.0);
}`
  }
};

function validateBbSource(code) {
  const errors = [];
  const lines = code.split("\n");
  let braceDepth = 0;

  lines.forEach((raw, idx) => {
    const lineNo = idx + 1;
    const line = raw.replace(/\/\/.*$/, "").trim();
    if (!line) return;

    if (/:\s*(f32|float|double|int|string)\b/.test(line)) {
      errors.push(`Line ${lineNo}: .bb uses f64, i32, bool, or str (never f32/float/int/string).`);
    }
    if (/\bfunction\s+\w+/.test(line)) {
      errors.push(`Line ${lineNo}: Use 'fn name(...)' instead of 'function'.`);
    }
    for (const ch of line) {
      if (ch === "{") braceDepth++;
      if (ch === "}") braceDepth--;
      if (braceDepth < 0) {
        errors.push(`Line ${lineNo}: Unexpected closing '}'.`);
        braceDepth = 0;
      }
    }
  });

  if (braceDepth > 0) {
    errors.push(`Unclosed '{' (${braceDepth} missing closing brace${braceDepth > 1 ? "s" : ""}).`);
  }
  return errors;
}

// Lightweight .bb -> JS sandbox transpiler for interactive browser preview
function compileBbToJs(code) {
  const lines = code.split("\n");
  const out = [];
  let inFn = false;

  for (let raw of lines) {
    const stripped = raw.replace(/\/\/.*$/, "");
    let s = stripped.trim();
    if (!s) continue;

    // Function definitions
    const fnMatch = s.match(/^fn\s+(\w+)\s*\(([^)]*)\)\s*(?:->\s*\w+)?\s*\{$/);
    if (fnMatch) {
      const fnName = fnMatch[1];
      const params = fnMatch[2]
        .split(",")
        .map((p) => p.trim().split(":")[0].trim())
        .filter(Boolean)
        .join(", ");
      out.push(`function ${fnName}(${params}) {`);
      inFn = true;
      continue;
    }

    // For-range loops: for i in 0..6 {
    const forMatch = s.match(/^for\s+(\w+)\s+in\s+([^.]+)\.\.([^{]+)\{$/);
    if (forMatch) {
      const [, v, start, end] = forMatch;
      out.push(`for (let ${v} = (${start.trim()}); ${v} < (${end.trim()}); ${v}++) {`);
      continue;
    }

    // If / else if / while without parens
    const ifMatch = s.match(/^(if|while)\s+([^{]+)\{$/);
    if (ifMatch) {
      out.push(`${ifMatch[1]} (${ifMatch[2].trim()}) {`);
      continue;
    }
    const elifMatch = s.match(/^\}\s*else\s+if\s+([^{]+)\{$/);
    if (elifMatch) {
      out.push(`} else if (${elifMatch[1].trim()}) {`);
      continue;
    }

    // let mut x: f64 = ... -> let x = ...
    s = s.replace(/^let\s+mut\s+(\w+)\s*(?::\s*\w+)?\s*=/, "let $1 =");
    s = s.replace(/^let\s+(\w+)\s*(?::\s*\w+)?\s*=/, "let $1 =");

    out.push(s);
    if (s === "}" && inFn) {
      inFn = false;
    }
  }

  out.push(`
    return {
      on_start: typeof on_start === "function" ? on_start : null,
      on_update: typeof on_update === "function" ? on_update : null
    };
  `);
  return out.join("\n");
}

class BbPlayground {
  constructor(canvas, consoleEl, validatorEl) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.consoleEl = consoleEl;
    this.validatorEl = validatorEl;
    this.running = true;
    this.yaw = 0.65;
    this.pitch = 0.45;
    this.dragging = false;
    this.lastX = 0;
    this.lastY = 0;
    this.hooks = { on_start: null, on_update: null };
    this.lastTime = performance.now();
    this.resetWorld();
    this.bindInput();
    this.loop = this.loop.bind(this);
    requestAnimationFrame(this.loop);
  }

  resetWorld() {
    this.nodes = {
      HeroCube: {
        name: "HeroCube",
        pos: [0, 1.0, 0],
        rot: [0, 0, 0],
        scale: [1, 1, 1],
        color: [0.9, 0.9, 0.94],
        emissive: [0.8, 0.8, 0.85, 0.35]
      }
    };
    this.extraNodes = [];
    this.lightIntensity = 1.4;
    this.logCount = 0;
  }

  clearConsole() {
    this.consoleEl.innerHTML = "";
  }

  appendConsole(msg, kind = "") {
    if (this.logCount > 80) return;
    this.logCount++;
    const div = document.createElement("div");
    div.className = `console-line ${kind}`;
    div.textContent = msg;
    this.consoleEl.appendChild(div);
    this.consoleEl.scrollTop = this.consoleEl.scrollHeight;
  }

  loadCode(code) {
    this.clearConsole();
    this.resetWorld();

    const errs = validateBbSource(code);
    if (errs.length > 0) {
      this.validatorEl.className = "validator-bar validator-err";
      this.validatorEl.textContent = errs[0];
      errs.forEach((e) => this.appendConsole(`[check] ${e}`, "err"));
      this.hooks = { on_start: null, on_update: null };
      return false;
    }

    const host = {
      sin: Math.sin,
      cos: Math.cos,
      tan: Math.tan,
      abs: Math.abs,
      sqrt: Math.sqrt,
      min: Math.min,
      max: Math.max,
      floor: Math.floor,
      ceil: Math.ceil,
      log: (m) => this.appendConsole(`[.bb] ${m}`),
      set_pos: (name, x, y, z) => {
        const n = this.nodes[name];
        if (n) n.pos = [Number(x) || 0, Number(y) || 0, Number(z) || 0];
      },
      move: (name, dx, dy, dz) => {
        const n = this.nodes[name];
        if (n) {
          n.pos[0] += Number(dx) || 0;
          n.pos[1] += Number(dy) || 0;
          n.pos[2] += Number(dz) || 0;
        }
      },
      rotate: (name, rx, ry, rz) => {
        const n = this.nodes[name];
        if (n) {
          n.rot[0] += Number(rx) || 0;
          n.rot[1] += Number(ry) || 0;
          n.rot[2] += Number(rz) || 0;
        }
      },
      set_rot: (name, rx, ry, rz) => {
        const n = this.nodes[name];
        if (n) n.rot = [Number(rx) || 0, Number(ry) || 0, Number(rz) || 0];
      },
      set_scale: (name, sx, sy, sz) => {
        const n = this.nodes[name];
        if (n) n.scale = [Number(sx) || 1, Number(sy) || 1, Number(sz) || 1];
      },
      set_material_color: (name, r, g, b) => {
        const n = this.nodes[name];
        if (n) n.color = [r, g, b];
      },
      set_emissive: (name, r, g, b, intensity) => {
        const n = this.nodes[name];
        if (n) n.emissive = [r, g, b, Number(intensity) || 0];
      },
      set_light_intensity: (_name, intensity) => {
        this.lightIntensity = Math.max(0.05, Number(intensity) || 0);
      },
      spawn_primitive: (_kind, x, y, z, sx = 0.6, sy = 0.6, sz = 0.6) => {
        if (this.extraNodes.length < 32) {
          this.extraNodes.push({
            pos: [x, y, z],
            rot: [0, 0, 0],
            scale: [sx, sy, sz],
            color: [0.55, 0.55, 0.6],
            emissive: [0, 0, 0, 0]
          });
        }
      }
    };

    try {
      const jsBody = compileBbToJs(code);
      const factory = new Function(...Object.keys(host), jsBody);
      this.hooks = factory(...Object.values(host));
      this.validatorEl.className = "validator-bar validator-ok";
      this.validatorEl.textContent = "OK · .bb syntax verified · 60 FPS preview live";
      this.appendConsole("[vm] Compiled .bb script cleanly.", "sys");
      if (this.hooks.on_start) this.hooks.on_start();
      return true;
    } catch (err) {
      this.validatorEl.className = "validator-bar validator-err";
      this.validatorEl.textContent = `Runtime error: ${err.message}`;
      this.appendConsole(`[err] ${err.message}`, "err");
      this.hooks = { on_start: null, on_update: null };
      return false;
    }
  }

  bindInput() {
    this.canvas.addEventListener("pointerdown", (e) => {
      this.dragging = true;
      this.lastX = e.clientX;
      this.lastY = e.clientY;
    });
    window.addEventListener("pointerup", () => {
      this.dragging = false;
    });
    window.addEventListener("pointermove", (e) => {
      if (!this.dragging) return;
      this.yaw += (e.clientX - this.lastX) * 0.008;
      this.pitch = Math.max(0.15, Math.min(1.25, this.pitch + (e.clientY - this.lastY) * 0.008));
      this.lastX = e.clientX;
      this.lastY = e.clientY;
    });
  }

  project(p, w, h) {
    const cy = Math.cos(this.yaw), sy = Math.sin(this.yaw);
    const cp = Math.cos(this.pitch), sp = Math.sin(this.pitch);
    const x1 = p[0] * cy - p[2] * sy;
    const z1 = p[0] * sy + p[2] * cy;
    const y2 = p[1] * cp - z1 * sp;
    const z2 = p[1] * sp + z1 * cp + 8.5;
    const fov = Math.min(w, h) * 0.92;
    const s = fov / Math.max(1.0, z2);
    return [w * 0.5 + x1 * s, h * 0.56 - y2 * s, z2];
  }

  drawCube(node, w, h) {
    const ctx = this.ctx;
    const [px, py, pz] = node.pos;
    const [rx, ry, rz] = node.rot;
    const [sx, sy, sz] = node.scale;

    const verts = [
      [-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5],
      [-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]
    ].map(([vx, vy, vz]) => {
      let x = vx * sx, y = vy * sy, z = vz * sz;
      // Rotate Y, X, Z
      const cy = Math.cos(ry), sny = Math.sin(ry);
      [x, z] = [x * cy - z * sny, x * sny + z * cy];
      const cx = Math.cos(rx), snx = Math.sin(rx);
      [y, z] = [y * cx - z * snx, y * snx + z * cx];
      const cz = Math.cos(rz), snz = Math.sin(rz);
      [x, y] = [x * cz - y * snz, x * snz + y * cz];
      return this.project([x + px, y + py, z + pz], w, h);
    });

    const faces = [
      [0, 1, 2, 3, 0.55],
      [4, 5, 6, 7, 0.95],
      [0, 1, 5, 4, 0.35],
      [2, 3, 7, 6, 1.0],
      [1, 2, 6, 5, 0.78],
      [0, 3, 7, 4, 0.62]
    ];

    const em = node.emissive[3] || 0;
    const sorted = faces
      .map((f) => ({
        idx: f,
        depth: (verts[f[0]][2] + verts[f[1]][2] + verts[f[2]][2] + verts[f[3]][2]) * 0.25
      }))
      .sort((a, b) => b.depth - a.depth);

    for (const face of sorted) {
      const [a, b, c, d, shade] = face.idx;
      const lit = Math.min(1.0, shade * (0.35 + this.lightIntensity * 0.42) + em * 0.38);
      const r = Math.round(Math.min(255, node.color[0] * 255 * lit));
      const g = Math.round(Math.min(255, node.color[1] * 255 * lit));
      const bl = Math.round(Math.min(255, node.color[2] * 255 * lit));

      ctx.beginPath();
      ctx.moveTo(verts[a][0], verts[a][1]);
      ctx.lineTo(verts[b][0], verts[b][1]);
      ctx.lineTo(verts[c][0], verts[c][1]);
      ctx.lineTo(verts[d][0], verts[d][1]);
      ctx.closePath();
      ctx.fillStyle = `rgb(${r},${g},${bl})`;
      ctx.fill();
      ctx.strokeStyle = "rgba(255,255,255,0.16)";
      ctx.lineWidth = 1;
      ctx.stroke();
    }
  }

  render() {
    const rect = this.canvas.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(200, Math.floor(rect.width * dpr));
    const h = Math.max(200, Math.floor(rect.height * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }

    const ctx = this.ctx;
    ctx.clearRect(0, 0, w, h);

    // Subtle GI bounce glow on the floor from HeroCube emissive + key light
    const hero = this.nodes.HeroCube;
    const floorPt = this.project([hero.pos[0], 0, hero.pos[2]], w, h);
    const glowStrength = Math.min(0.45, 0.08 + (hero.emissive[3] * 0.12) + this.lightIntensity * 0.07);
    const grad = ctx.createRadialGradient(floorPt[0], floorPt[1], 8, floorPt[0], floorPt[1], w * 0.36);
    grad.addColorStop(0, `rgba(255,255,255,${glowStrength.toFixed(3)})`);
    grad.addColorStop(1, "rgba(255,255,255,0)");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);

    // Monochrome architectural floor grid
    ctx.strokeStyle = "rgba(255,255,255,0.09)";
    ctx.lineWidth = 1;
    for (let i = -4; i <= 4; i++) {
      const a = this.project([i, 0, -4], w, h);
      const b = this.project([i, 0, 4], w, h);
      ctx.beginPath();
      ctx.moveTo(a[0], a[1]);
      ctx.lineTo(b[0], b[1]);
      ctx.stroke();

      const c = this.project([-4, 0, i], w, h);
      const d = this.project([4, 0, i], w, h);
      ctx.beginPath();
      ctx.moveTo(c[0], c[1]);
      ctx.lineTo(d[0], d[1]);
      ctx.stroke();
    }

    const allNodes = [...this.extraNodes, hero];
    allNodes.sort((a, b) => this.project(b.pos, w, h)[2] - this.project(a.pos, w, h)[2]);
    for (const node of allNodes) {
      this.drawCube(node, w, h);
    }
  }

  loop(now) {
    const dt = Math.min(0.05, Math.max(0.001, (now - this.lastTime) / 1000));
    this.lastTime = now;
    if (this.running && this.hooks.on_update) {
      try {
        this.hooks.on_update(dt);
      } catch (err) {
        this.appendConsole(`[err] ${err.message}`, "err");
        this.hooks.on_update = null;
      }
    }
    this.render();
    requestAnimationFrame(this.loop);
  }
}

window.BB_PRESETS = BB_PRESETS;
window.BbPlayground = BbPlayground;
