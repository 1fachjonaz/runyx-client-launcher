import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { RotateCcw, Upload } from "lucide-react";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { api, errText, type SkinData } from "../api";

type Rect = [number, number, number, number];

/** Front or back of a skin, flat pixel art (base layer + overlay), 16 x 32 skin pixels. */
function SkinView({ skin, slim, back, scale = 10 }: { skin: string; slim: boolean; back: boolean; scale?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    if (!c || !skin) return;
    const img = new Image();
    img.onload = () => {
      const g = c.getContext("2d");
      if (!g) return;
      g.imageSmoothingEnabled = false;
      g.clearRect(0, 0, c.width, c.height);
      const legacy = img.height === 32;
      const a = slim ? 3 : 4;
      const draw = (src: Rect, dx: number, dy: number, mirror = false) => {
        const [sx, sy, w, h] = src;
        g.save();
        if (mirror) {
          g.translate((dx + w) * scale, dy * scale);
          g.scale(-1, 1);
          g.drawImage(img, sx, sy, w, h, 0, 0, w * scale, h * scale);
        } else {
          g.drawImage(img, sx, sy, w, h, dx * scale, dy * scale, w * scale, h * scale);
        }
        g.restore();
      };
      // [base, overlay] rectangles for the visible side
      const P = back
        ? {
          head: [[24, 8, 8, 8], [56, 8, 8, 8]], body: [[32, 20, 8, 12], [32, 36, 8, 12]],
          rArm: [[44 + 4 + a, 20, a, 12], [44 + 4 + a, 36, a, 12]], lArm: [[36 + 4 + a, 52, a, 12], [52 + 4 + a, 52, a, 12]],
          rLeg: [[12, 20, 4, 12], [12, 36, 4, 12]], lLeg: [[28, 52, 4, 12], [12, 52, 4, 12]],
        }
        : {
          head: [[8, 8, 8, 8], [40, 8, 8, 8]], body: [[20, 20, 8, 12], [20, 36, 8, 12]],
          rArm: [[44, 20, a, 12], [44, 36, a, 12]], lArm: [[36, 52, a, 12], [52, 52, a, 12]],
          rLeg: [[4, 20, 4, 12], [4, 36, 4, 12]], lLeg: [[20, 52, 4, 12], [4, 52, 4, 12]],
        };
      const ax = 4 - a;
      // viewer's left = player's right on the front, player's left on the back
      const leftArm = back ? "lArm" : "rArm", rightArm = back ? "rArm" : "lArm";
      const leftLeg = back ? "lLeg" : "rLeg", rightLeg = back ? "rLeg" : "lLeg";
      const parts: [keyof typeof P, number, number][] = [
        ["body", 4, 8], [leftArm as keyof typeof P, ax, 8], [rightArm as keyof typeof P, 12, 8],
        [leftLeg as keyof typeof P, 4, 20], [rightLeg as keyof typeof P, 8, 20], ["head", 4, 0],
      ];
      for (const layer of [0, 1]) {
        for (const [name, dx, dy] of parts) {
          const isLeftLimb = name === "lArm" || name === "lLeg";
          if (legacy && layer === 1 && (isLeftLimb || name === "body" || name.endsWith("Leg") || name.endsWith("Arm"))) continue;
          if (legacy && isLeftLimb) {
            // old 64x32 skins: the left limbs are the mirrored right limbs
            draw(P[name === "lArm" ? "rArm" : "rLeg"][0] as Rect, dx, dy, true);
            continue;
          }
          draw(P[name][layer] as Rect, dx, dy);
        }
      }
    };
    img.src = skin;
  }, [skin, slim, back, scale]);
  return <canvas ref={ref} width={16 * scale} height={32 * scale} className="skin-canvas" />;
}

export default function Skins() {
  const L = useLauncher();
  const [skin, setSkin] = useState<SkinData | null>(null);
  const [variant, setVariant] = useState("classic");
  const [busy, setBusy] = useState(false);
  const logged = !!L.accounts.selected;
  const active = L.accounts.accounts.find((a) => a.uuid === L.accounts.selected);

  useEffect(() => {
    if (!logged) return;
    api.skin().then((s) => { setSkin(s); setVariant(s.variant === "slim" ? "slim" : "classic"); })
      .catch((e) => L.toast({ kind: "error", text: errText(e) }));
  }, [logged]); // eslint-disable-line react-hooks/exhaustive-deps

  const upload = async () => {
    const path = await open({ multiple: false, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (!path || Array.isArray(path)) return;
    setBusy(true);
    try {
      setSkin(await api.skinUpload(path, variant));
      L.toast({ kind: "ok", text: t("skin.saved") });
      L.refreshAccounts();
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setBusy(false);
    }
  };
  const reset = async () => {
    setBusy(true);
    try {
      setSkin(await api.skinReset());
      L.toast({ kind: "ok", text: t("skin.saved") });
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setBusy(false);
    }
  };
  const data = skin?.data || active?.skin || "";
  return (
    <div className="view skins">
      <h1>{t("skin.title")}</h1>
      <p className="lead">{t("skin.sub")}</p>
      {!logged ? (
        <div className="glass shop-empty">
          <div>{t("skin.login")}</div>
          <button className="btn primary small" onClick={() => L.setAccountsOpen(true)}>{t("shop.login_btn")}</button>
        </div>
      ) : (
        <div className="skin-layout">
          <div className="glass skin-stage">
            <div className="skin-pair">
              <div><SkinView skin={data} slim={variant === "slim"} back={false} /><span>{t("skin.front")}</span></div>
              <div><SkinView skin={data} slim={variant === "slim"} back /><span>{t("skin.back")}</span></div>
            </div>
            <b className="skin-name">{active?.name}</b>
          </div>
          <div className="glass card skin-side">
            <div className="row">
              <label>{t("skin.model")}</label>
              <div className="seg">
                <button className={variant === "classic" ? "on" : ""} onClick={() => setVariant("classic")}>{t("skin.classic")}</button>
                <button className={variant === "slim" ? "on" : ""} onClick={() => setVariant("slim")}>{t("skin.slim")}</button>
              </div>
            </div>
            <button className="btn primary" disabled={busy} onClick={upload}>{busy ? <span className="spinner" style={{ width: 14, height: 14 }} /> : <Upload size={16} />}{t("skin.upload")}</button>
            <button className="btn" disabled={busy} onClick={reset}><RotateCcw size={16} />{t("skin.reset")}</button>
            <p className="hint">{t("skin.hint")}</p>
          </div>
        </div>
      )}
    </div>
  );
}
