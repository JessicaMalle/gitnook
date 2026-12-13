import { useEffect, useRef } from "react";

interface AmbientBackdropProps {
  paused: boolean;
}

interface Firefly {
  x: number;
  y: number;
  vx: number;
  vy: number;
  baseR: number;
  phase: number;
  breathSpeed: number;
  tint: "violet" | "rose" | "pearl";
  isStar: boolean;
}

interface Ripple {
  x: number;
  y: number;
  age: number;
  duration: number;
  maxRadius: number;
  tint: "violet" | "rose";
}

interface BurstSparkle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  age: number;
  duration: number;
  size: number;
  rot: number;
  vRot: number;
  tint: "violet" | "rose" | "pearl";
}

function isDarkActive(): boolean {
  const explicit = document.documentElement.getAttribute("data-theme");
  if (explicit === "dark") return true;
  if (explicit === "light") return false;
  return window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ?? true;
}

function drawFourPointStar(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  rotation: number,
) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(rotation);
  ctx.beginPath();
  const inner = r * 0.28;
  for (let i = 0; i < 8; i++) {
    const rad = i % 2 === 0 ? r : inner;
    const angle = (i * Math.PI) / 4;
    const px = Math.cos(angle) * rad;
    const py = Math.sin(angle) * rad;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

export function AmbientBackdrop({ paused }: AmbientBackdropProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const spotlightRef = useRef<HTMLDivElement | null>(null);
  const nookiStageRef = useRef<HTMLDivElement | null>(null);
  const nookiAuraRef = useRef<HTMLDivElement | null>(null);
  const nookiImgRef = useRef<HTMLImageElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const spotlight = spotlightRef.current;
    const nookiStage = nookiStageRef.current;
    const nookiAura = nookiAuraRef.current;
    const nookiImg = nookiImgRef.current;
    if (!canvas || !spotlight || !nookiStage || !nookiAura || !nookiImg) return;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const reducedMotion =
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
    const active = !paused && !reducedMotion;

    let width = window.innerWidth;
    let height = window.innerHeight;
    let dpr = Math.min(window.devicePixelRatio || 1, 2);

    const resize = () => {
      width = window.innerWidth;
      height = window.innerHeight;
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.max(1, Math.floor(width * dpr));
      canvas.height = Math.max(1, Math.floor(height * dpr));
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();

    // Seed 34 soft fireflies and tiny 4-point sparkles
    const fireflies: Firefly[] = Array.from({ length: 34 }, (_, i) => ({
      x: ((i * 197 + 43) % 1000) * 0.001 * width,
      y: ((i * 313 + 91) % 1000) * 0.001 * height,
      vx: ((i % 7) - 3) * 0.045,
      vy: -0.06 - (i % 5) * 0.025,
      baseR: 1.5 + (i % 4) * 0.75,
      phase: i * 0.63,
      breathSpeed: 0.55 + (i % 6) * 0.14, // 4–7s slow breathing cycle
      tint: i % 3 === 0 ? "violet" : i % 3 === 1 ? "rose" : "pearl",
      isStar: i % 4 === 0,
    }));

    const ripples: Ripple[] = [];
    const sparkles: BurstSparkle[] = [];

    const pointer = {
      tx: width * 0.5,
      ty: height * 0.5,
      x: width * 0.5,
      y: height * 0.5,
      spotOpacity: 0,
      targetSpotOpacity: 0,
      inside: false,
    };

    const nookiState = {
      px: 0,
      py: 0,
      rot: 0,
      scale: 1,
      wake: 0,
      leafEmitCooldown: 0,
    };

    const spawnBurst = (
      cx: number,
      cy: number,
      count: number,
      speedScale = 1,
      upwardBias = 0.25,
    ) => {
      const tints: Array<"violet" | "rose" | "pearl"> = ["violet", "rose", "pearl"];
      for (let i = 0; i < count; i++) {
        const angle = (Math.PI * 2 * i) / count + (Math.random() - 0.5) * 0.55;
        const speed = (0.35 + Math.random() * 0.65) * speedScale;
        sparkles.push({
          x: cx + (Math.random() - 0.5) * 14,
          y: cy + (Math.random() - 0.5) * 14,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * speed - upwardBias,
          age: 0,
          duration: 1.1 + Math.random() * 0.75,
          size: 3.5 + Math.random() * 3.8,
          rot: Math.random() * Math.PI,
          vRot: (Math.random() - 0.5) * 1.4,
          tint: tints[i % tints.length],
        });
      }
      if (sparkles.length > 90) {
        sparkles.splice(0, sparkles.length - 90);
      }
    };

    const getNookiRectCenter = () => {
      const rect = nookiStage.getBoundingClientRect();
      return {
        cx: rect.left + rect.width * 0.5,
        cy: rect.top + rect.height * 0.52,
        leafX: rect.left + rect.width * 0.5,
        leafY: rect.top + rect.height * 0.16,
        radius: Math.max(rect.width, rect.height) * 0.55,
      };
    };

    // Static clean frame when paused or reduced-motion is active
    const applyStaticState = () => {
      const dark = isDarkActive();
      ctx.clearRect(0, 0, width, height);
      spotlight.style.opacity = "0";
      nookiStage.style.transform = "translate3d(0px, 0px, 0px) rotate(0deg) scale(1)";
      nookiImg.style.opacity = dark ? "0.22" : "0.16";
      nookiAura.style.opacity = dark ? "0.42" : "0.28";
      nookiAura.style.transform = "scale(1)";

      // Draw gentle static stars so backdrop retains atmosphere even when paused
      const palette = dark
        ? {
            violet: "rgba(192, 132, 252, 0.24)",
            rose: "rgba(244, 114, 182, 0.20)",
            pearl: "rgba(245, 232, 255, 0.20)",
          }
        : {
            violet: "rgba(139, 92, 246, 0.18)",
            rose: "rgba(236, 72, 153, 0.15)",
            pearl: "rgba(167, 139, 250, 0.16)",
          };
      for (const f of fireflies) {
        ctx.fillStyle = palette[f.tint];
        if (f.isStar) {
          drawFourPointStar(ctx, f.x, f.y, f.baseR * 1.9, f.phase);
        } else {
          ctx.beginPath();
          ctx.arc(f.x, f.y, f.baseR, 0, Math.PI * 2);
          ctx.fill();
        }
      }
    };

    if (!active) {
      applyStaticState();
      const onThemeOrResize = () => {
        resize();
        applyStaticState();
      };
      window.addEventListener("resize", onThemeOrResize);
      const themeObserver = new MutationObserver(applyStaticState);
      themeObserver.observe(document.documentElement, {
        attributes: true,
        attributeFilter: ["data-theme"],
      });
      return () => {
        window.removeEventListener("resize", onThemeOrResize);
        themeObserver.disconnect();
      };
    }

    const onPointerMove = (e: PointerEvent) => {
      pointer.tx = e.clientX;
      pointer.ty = e.clientY;
      pointer.targetSpotOpacity = 1;
      if (!pointer.inside) {
        pointer.x = e.clientX;
        pointer.y = e.clientY;
        pointer.inside = true;
      }
    };

    const onPointerLeave = () => {
      pointer.targetSpotOpacity = 0;
      pointer.inside = false;
    };

    const onPointerDown = (e: PointerEvent) => {
      pointer.tx = e.clientX;
      pointer.ty = e.clientY;
      pointer.targetSpotOpacity = 1;

      const nooki = getNookiRectCenter();
      const distNooki = Math.hypot(e.clientX - nooki.cx, e.clientY - nooki.cy);
      const nearNooki = distNooki < Math.max(220, nooki.radius);

      ripples.push({
        x: e.clientX,
        y: e.clientY,
        age: 0,
        duration: 1.35,
        maxRadius: nearNooki ? 155 : 110,
        tint: nearNooki ? "rose" : "violet",
      });
      if (nearNooki) {
        ripples.push({
          x: e.clientX,
          y: e.clientY,
          age: -0.14,
          duration: 1.5,
          maxRadius: 210,
          tint: "violet",
        });
        spawnBurst(e.clientX, e.clientY, 12, 1.3, 0.45);
      } else {
        spawnBurst(e.clientX, e.clientY, 7, 1.0, 0.28);
      }
      if (ripples.length > 12) {
        ripples.splice(0, ripples.length - 12);
      }
    };

    window.addEventListener("resize", resize);
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    document.addEventListener("pointerleave", onPointerLeave);
    window.addEventListener("pointerdown", onPointerDown, { passive: true });

    let rafId = 0;
    let lastTime = performance.now();
    let elapsed = 0;
    let isHidden = document.hidden;

    const frame = (now: number) => {
      if (isHidden) {
        rafId = 0;
        return;
      }

      const rawDt = (now - lastTime) * 0.001;
      lastTime = now;
      const dt = Math.min(rawDt, 0.05);
      elapsed += dt;

      const dark = isDarkActive();

      // Smooth spring cursor spotlight
      pointer.x += (pointer.tx - pointer.x) * 0.055;
      pointer.y += (pointer.ty - pointer.y) * 0.055;
      pointer.spotOpacity += (pointer.targetSpotOpacity - pointer.spotOpacity) * 0.06;

      spotlight.style.transform = `translate3d(${pointer.x - 270}px, ${pointer.y - 270}px, 0)`;
      spotlight.style.opacity = (pointer.spotOpacity * (dark ? 0.92 : 0.72)).toFixed(3);

      // Update & animate Nooki mascot stage
      const nookiCenter = getNookiRectCenter();
      const dxNooki = pointer.x - nookiCenter.cx;
      const dyNooki = pointer.y - nookiCenter.cy;
      const distToNooki = Math.hypot(dxNooki, dyNooki);
      const targetWake = pointer.inside
        ? Math.max(0, Math.min(1, 1 - distToNooki / 260))
        : 0;
      nookiState.wake += (targetWake - nookiState.wake) * 0.045;

      // Occasional gentle leaf sparkles when cursor awakens Nooki
      nookiState.leafEmitCooldown = Math.max(0, nookiState.leafEmitCooldown - dt);
      if (nookiState.wake > 0.35 && nookiState.leafEmitCooldown <= 0) {
        spawnBurst(nookiCenter.leafX, nookiCenter.leafY, 2, 0.55, 0.55);
        nookiState.leafEmitCooldown = 0.65;
      }

      const floatY = Math.sin(elapsed * 0.57) * 11;
      const floatX = Math.cos(elapsed * 0.39) * 6;
      const breathe = Math.sin(elapsed * 0.85) * 0.011;

      const normX = width > 0 ? (pointer.x / width - 0.5) * 2 : 0;
      const normY = height > 0 ? (pointer.y / height - 0.5) * 2 : 0;
      const targetPx = floatX + normX * 22;
      const targetPy = floatY + normY * 18 - nookiState.wake * 8;
      const targetRot = normX * 3.2 + Math.sin(elapsed * 0.45) * 1.4;
      const targetScale = 1.01 + breathe + nookiState.wake * 0.055;

      nookiState.px += (targetPx - nookiState.px) * 0.05;
      nookiState.py += (targetPy - nookiState.py) * 0.05;
      nookiState.rot += (targetRot - nookiState.rot) * 0.05;
      nookiState.scale += (targetScale - nookiState.scale) * 0.06;

      nookiStage.style.transform = `translate3d(${nookiState.px.toFixed(2)}px, ${nookiState.py.toFixed(2)}px, 0) rotate(${nookiState.rot.toFixed(2)}deg) scale(${nookiState.scale.toFixed(4)})`;

      const restOpacity = dark ? 0.22 : 0.16;
      const wakeOpacity = dark ? 0.38 : 0.30;
      const imgOpacity = restOpacity + (wakeOpacity - restOpacity) * nookiState.wake;
      nookiImg.style.opacity = imgOpacity.toFixed(3);

      const auraBase = dark ? 0.48 : 0.30;
      const auraWake = dark ? 0.88 : 0.62;
      nookiAura.style.opacity = (auraBase + (auraWake - auraBase) * nookiState.wake).toFixed(3);
      nookiAura.style.transform = `scale(${(1 + nookiState.wake * 0.16).toFixed(3)})`;

      // Canvas fireflies, subtle constellation lines, ripples & burst stars
      ctx.clearRect(0, 0, width, height);

      const hoverRadius = 165;
      const hoverRadiusSq = hoverRadius * hoverRadius;

      for (let i = 0; i < fireflies.length; i++) {
        const f = fireflies[i];
        f.x += f.vx * dt * 60 + Math.sin(elapsed * 0.4 + f.phase) * 0.09;
        f.y += f.vy * dt * 60;

        let hoverBoost = 0;
        if (pointer.spotOpacity > 0.05) {
          const dx = f.x - pointer.x;
          const dy = f.y - pointer.y;
          const distSq = dx * dx + dy * dy;
          if (distSq < hoverRadiusSq && distSq > 1) {
            const dist = Math.sqrt(distSq);
            const force = (1 - dist / hoverRadius);
            hoverBoost = force;
            // Gentle radial part + subtle orbital swirl around cursor
            const nx = dx / dist;
            const ny = dy / dist;
            f.x += (nx * 0.55 - ny * 0.32) * force * dt * 42;
            f.y += (ny * 0.55 + nx * 0.32) * force * dt * 42;
          }
        }

        // Seamless wrap-around
        if (f.y < -20) {
          f.y = height + 20;
          f.x = ((f.x + width * 0.37) % Math.max(1, width));
        }
        if (f.x < -20) f.x = width + 20;
        if (f.x > width + 20) f.x = -20;

        // Smooth sine breathing opacity (never flashes rapidly)
        const breath = 0.5 + 0.5 * Math.sin(elapsed * f.breathSpeed + f.phase);
        const alpha = (dark ? 0.16 + breath * 0.32 : 0.12 + breath * 0.24) + hoverBoost * 0.28;

        const rgb =
          f.tint === "violet"
            ? dark
              ? "192, 132, 252"
              : "139, 92, 246"
            : f.tint === "rose"
              ? dark
                ? "244, 114, 182"
                : "219, 39, 119"
              : dark
                ? "248, 232, 255"
                : "167, 139, 250";

        ctx.fillStyle = `rgba(${rgb}, ${Math.min(0.85, alpha).toFixed(3)})`;
        if (f.isStar) {
          drawFourPointStar(
            ctx,
            f.x,
            f.y,
            f.baseR * (1.85 + breath * 0.35 + hoverBoost * 0.4),
            elapsed * 0.25 + f.phase,
          );
        } else {
          ctx.beginPath();
          ctx.arc(f.x, f.y, f.baseR * (0.95 + hoverBoost * 0.45), 0, Math.PI * 2);
          ctx.fill();
        }

        // Ultra-subtle constellation thread to cursor when close
        if (hoverBoost > 0.15 && pointer.spotOpacity > 0.08) {
          const lineAlpha = Math.min(0.14, hoverBoost * 0.16 * pointer.spotOpacity);
          ctx.strokeStyle = dark
            ? `rgba(216, 180, 254, ${lineAlpha.toFixed(3)})`
            : `rgba(147, 51, 234, ${lineAlpha.toFixed(3)})`;
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(f.x, f.y);
          ctx.lineTo(pointer.x, pointer.y);
          ctx.stroke();
        }
      }

      // Soft concentric click ripples
      for (let i = ripples.length - 1; i >= 0; i--) {
        const rp = ripples[i];
        rp.age += dt;
        if (rp.age < 0) continue;
        const p = rp.age / rp.duration;
        if (p >= 1) {
          ripples.splice(i, 1);
          continue;
        }
        const ease = 1 - Math.pow(1 - p, 3);
        const radius = 10 + ease * rp.maxRadius;
        const alpha = (1 - p) * (1 - p) * (dark ? 0.34 : 0.24);
        const rgb =
          rp.tint === "rose"
            ? dark
              ? "244, 114, 182"
              : "219, 39, 119"
            : dark
              ? "192, 132, 252"
              : "139, 92, 246";
        ctx.strokeStyle = `rgba(${rgb}, ${alpha.toFixed(3)})`;
        ctx.lineWidth = 1.6 * (1 - p * 0.5);
        ctx.beginPath();
        ctx.arc(rp.x, rp.y, radius, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Soft burst sparkles
      for (let i = sparkles.length - 1; i >= 0; i--) {
        const sp = sparkles[i];
        sp.age += dt;
        const p = sp.age / sp.duration;
        if (p >= 1) {
          sparkles.splice(i, 1);
          continue;
        }
        sp.x += sp.vx * dt * 60;
        sp.y += sp.vy * dt * 60;
        sp.vx *= 0.975;
        sp.vy *= 0.975;
        sp.vy -= 0.008;
        sp.rot += sp.vRot * dt;

        const fade = p < 0.2 ? p / 0.2 : 1 - (p - 0.2) / 0.8;
        const alpha = Math.max(0, fade * (dark ? 0.72 : 0.55));
        const rgb =
          sp.tint === "rose"
            ? dark
              ? "244, 114, 182"
              : "219, 39, 119"
            : sp.tint === "violet"
              ? dark
                ? "192, 132, 252"
                : "139, 92, 246"
              : dark
                ? "250, 240, 255"
                : "167, 139, 250";
        ctx.fillStyle = `rgba(${rgb}, ${alpha.toFixed(3)})`;
        drawFourPointStar(ctx, sp.x, sp.y, sp.size * (0.65 + fade * 0.45), sp.rot);
      }

      rafId = window.requestAnimationFrame(frame);
    };

    const onVisibilityChange = () => {
      isHidden = document.hidden;
      if (!isHidden && rafId === 0) {
        lastTime = performance.now();
        rafId = window.requestAnimationFrame(frame);
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);

    if (!isHidden) {
      rafId = window.requestAnimationFrame(frame);
    }

    return () => {
      if (rafId) window.cancelAnimationFrame(rafId);
      window.removeEventListener("resize", resize);
      window.removeEventListener("pointermove", onPointerMove);
      document.removeEventListener("pointerleave", onPointerLeave);
      window.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [paused]);

  return (
    <div
      className={`ambient-backdrop ${paused ? "is-paused" : ""}`}
      aria-hidden="true"
    >
      <div className="ambient-orb orb-1" />
      <div className="ambient-orb orb-2" />
      <div className="ambient-orb orb-3" />
      <div ref={spotlightRef} className="ambient-spotlight" />
      <canvas ref={canvasRef} className="ambient-canvas" />
      <div ref={nookiStageRef} className="ambient-nooki-stage">
        <div ref={nookiAuraRef} className="ambient-nooki-aura" />
        <img
          ref={nookiImgRef}
          src="/nooki-ambient.png"
          alt=""
          className="ambient-nooki-img"
          draggable={false}
        />
      </div>
    </div>
  );
}
