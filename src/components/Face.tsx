import { useEffect, useRef } from "react";
import { User } from "lucide-react";

// Draws the face (and hat layer) of a Minecraft skin.
export function Face({ skin, size = 32 }: { skin: string; size?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    if (!c || !skin) return;
    const img = new Image();
    img.onload = () => {
      const g = c.getContext("2d");
      if (!g) return;
      g.imageSmoothingEnabled = false;
      g.clearRect(0, 0, size, size);
      g.drawImage(img, 8, 8, 8, 8, 0, 0, size, size);
      g.drawImage(img, 40, 8, 8, 8, 0, 0, size, size);
    };
    img.src = skin;
  }, [skin, size]);
  if (!skin) return <User size={size * 0.6} />;
  return <canvas ref={ref} width={size} height={size} style={{ width: size, height: size, borderRadius: 6 }} />;
}
