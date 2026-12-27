import fs from 'node:fs';
import { chromium } from '../node_modules/playwright/index.mjs';

const OUT_PATH = new URL('../public/boards/hearthstone-board.jpg', import.meta.url).pathname;

const html = `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * { margin: 0; padding: 0; box-sizing: border-box; }
  html, body { width: 1280px; height: 720px; overflow: hidden; background: #0f1b28; }
  canvas { display: block; width: 1280px; height: 720px; }
</style>
</head>
<body>
<canvas id="c" width="2560" height="1440"></canvas>
<script>
const canvas = document.getElementById('c');
const ctx = canvas.getContext('2d');
const W = 2560, H = 1440;

let seed = 421337;
function rand() {
  seed = (seed * 1664525 + 1013904223) >>> 0;
  return seed / 4294967296;
}

function roundRect(x, y, w, h, r) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + w - r, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r);
  ctx.lineTo(x + w, y + h - r);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  ctx.lineTo(x + r, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

// 1. TAVERN DEEP SLATE-BLUE VELVET OUTER TABLETOP
const bgGrad = ctx.createRadialGradient(W * 0.5, H * 0.45, 220, W * 0.5, H * 0.5, W * 0.65);
bgGrad.addColorStop(0, '#22384f');
bgGrad.addColorStop(0.55, '#162636');
bgGrad.addColorStop(1, '#0c1520');
ctx.fillStyle = bgGrad;
ctx.fillRect(0, 0, W, H);

ctx.save();
ctx.globalAlpha = 0.045;
for (let i = 0; i < 6500; i++) {
  const x = rand() * W;
  const y = rand() * H;
  ctx.fillStyle = rand() > 0.5 ? '#9ec5e8' : '#050a10';
  ctx.fillRect(x, y, 2 + rand() * 3, 2);
}
ctx.restore();

// Board outer bounds (exact 16:9 Hearthstone proportions: 11.5%..88.5% X, 2.5%..97.5% Y)
const bx = W * 0.115;
const by = H * 0.025;
const bw = W * 0.77;
const bh = H * 0.95;

// 2. OUTER DROP SHADOW UNDER CARVED WOODEN BOARD
ctx.save();
ctx.shadowColor = 'rgba(2, 6, 12, 0.85)';
ctx.shadowBlur = 46;
ctx.shadowOffsetY = 14;
roundRect(bx, by, bw, bh, 38);
ctx.fillStyle = '#3b2413';
ctx.fill();
ctx.restore();

// 3. CARVED WALNUT & OAK WOODEN BOARD FRAME
ctx.save();
roundRect(bx, by, bw, bh, 38);
const woodGrad = ctx.createLinearGradient(bx, by, bx + bw, by + bh);
woodGrad.addColorStop(0, '#784c27');
woodGrad.addColorStop(0.28, '#5a3619');
woodGrad.addColorStop(0.55, '#6b411f');
woodGrad.addColorStop(0.85, '#472811');
woodGrad.addColorStop(1, '#331b0a');
ctx.fillStyle = woodGrad;
ctx.fill();
ctx.clip();

ctx.globalAlpha = 0.14;
for (let i = 0; i < 420; i++) {
  const y = by + rand() * bh;
  ctx.strokeStyle = rand() > 0.5 ? '#261306' : '#a87442';
  ctx.lineWidth = 1.5 + rand() * 4;
  ctx.beginPath();
  ctx.moveTo(bx, y);
  ctx.bezierCurveTo(
    bx + bw * 0.33, y + (rand() - 0.5) * 18,
    bx + bw * 0.66, y + (rand() - 0.5) * 18,
    bx + bw, y + (rand() - 0.5) * 12
  );
  ctx.stroke();
}
ctx.restore();

ctx.save();
roundRect(bx + 6, by + 6, bw - 12, bh - 12, 34);
ctx.strokeStyle = '#b98945';
ctx.lineWidth = 6;
ctx.stroke();
roundRect(bx + 12, by + 12, bw - 24, bh - 24, 30);
ctx.strokeStyle = 'rgba(26, 13, 5, 0.68)';
ctx.lineWidth = 5;
ctx.stroke();
ctx.restore();

// 4. INNER SCULPTED STONE ARENA BORDER + WARM SUNLIT SANDSTONE FLOOR
const sx = W * 0.158;
const sy = H * 0.088;
const sw = W * 0.662;
const sh = H * 0.824;

ctx.save();
roundRect(sx - 18, sy - 18, sw + 36, sh + 36, 30);
const rimGrad = ctx.createLinearGradient(sx, sy - 18, sx, sy + sh + 18);
rimGrad.addColorStop(0, '#9d8968');
rimGrad.addColorStop(0.5, '#7c6a4e');
rimGrad.addColorStop(1, '#594a34');
ctx.fillStyle = rimGrad;
ctx.fill();
ctx.strokeStyle = '#332617';
ctx.lineWidth = 5;
ctx.stroke();
ctx.restore();

ctx.save();
roundRect(sx, sy, sw, sh, 22);
const sandGrad = ctx.createRadialGradient(W * 0.49, H * 0.48, 120, W * 0.49, H * 0.5, sw * 0.68);
sandGrad.addColorStop(0, '#dfca9b');
sandGrad.addColorStop(0.38, '#cfb582');
sandGrad.addColorStop(0.74, '#b89a67');
sandGrad.addColorStop(1, '#987a4b');
ctx.fillStyle = sandGrad;
ctx.fill();
ctx.clip();

ctx.strokeStyle = 'rgba(84, 62, 34, 0.22)';
ctx.lineWidth = 3;
const rows = 6, cols = 8;
for (let r = 1; r < rows; r++) {
  const y = sy + (sh / rows) * r;
  ctx.beginPath();
  ctx.moveTo(sx, y);
  for (let x = sx; x <= sx + sw; x += 60) {
    ctx.lineTo(x, y + Math.sin(x * 0.015 + r) * 3);
  }
  ctx.stroke();
}
for (let r = 0; r < rows; r++) {
  const y0 = sy + (sh / rows) * r;
  const y1 = sy + (sh / rows) * (r + 1);
  const offset = (r % 2) * (sw / cols) * 0.5;
  for (let c = 0; c <= cols; c++) {
    const x = sx + c * (sw / cols) + offset;
    ctx.beginPath();
    ctx.moveTo(x, y0);
    ctx.lineTo(x + (rand() - 0.5) * 6, y1);
    ctx.stroke();
  }
}

for (let i = 0; i < 16000; i++) {
  const x = sx + rand() * sw;
  const y = sy + rand() * sh;
  const rad = 1 + rand() * 3.5;
  ctx.fillStyle = rand() > 0.48 ? 'rgba(255, 245, 214, 0.09)' : 'rgba(72, 50, 22, 0.08)';
  ctx.beginPath();
  ctx.arc(x, y, rad, 0, Math.PI * 2);
  ctx.fill();
}

const vig = ctx.createRadialGradient(W * 0.49, H * 0.48, sw * 0.28, W * 0.49, H * 0.48, sw * 0.65);
vig.addColorStop(0, 'rgba(255, 244, 210, 0.08)');
vig.addColorStop(1, 'rgba(42, 26, 10, 0.34)');
ctx.fillStyle = vig;
ctx.fillRect(sx, sy, sw, sh);

// Iconic Hearthstone center horizontal sandstone dividing crack & subtle Poké-circle relief
const midY = H * 0.486;
ctx.strokeStyle = 'rgba(66, 46, 22, 0.52)';
ctx.lineWidth = 6;
ctx.beginPath();
ctx.moveTo(sx + 18, midY);
for (let x = sx + 18; x <= sx + sw - 18; x += 48) {
  ctx.lineTo(x, midY + Math.sin(x * 0.012) * 2.5);
}
ctx.stroke();
ctx.strokeStyle = 'rgba(248, 232, 188, 0.32)';
ctx.lineWidth = 2.5;
ctx.beginPath();
ctx.moveTo(sx + 18, midY + 4);
ctx.lineTo(sx + sw - 18, midY + 4);
ctx.stroke();

ctx.save();
ctx.translate(W * 0.5, midY);
ctx.strokeStyle = 'rgba(84, 58, 28, 0.24)';
ctx.lineWidth = 7;
ctx.beginPath();
ctx.arc(0, 0, 128, 0, Math.PI * 2);
ctx.stroke();
ctx.beginPath();
ctx.arc(0, 0, 40, 0, Math.PI * 2);
ctx.stroke();
ctx.strokeStyle = 'rgba(252, 238, 198, 0.2)';
ctx.lineWidth = 3;
ctx.beginPath();
ctx.arc(0, 3, 128, 0, Math.PI * 2);
ctx.stroke();
ctx.restore();

function drawHeroAlcove(cx, cy) {
  ctx.save();
  const g = ctx.createRadialGradient(cx, cy, 20, cx, cy, 160);
  g.addColorStop(0, 'rgba(72, 48, 22, 0.34)');
  g.addColorStop(0.75, 'rgba(72, 48, 22, 0.14)');
  g.addColorStop(1, 'rgba(72, 48, 22, 0)');
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.arc(cx, cy, 160, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}
drawHeroAlcove(W * 0.5, H * 0.12);
drawHeroAlcove(W * 0.5, H * 0.78);

ctx.restore();

ctx.save();
roundRect(sx, sy, sw, sh, 22);
ctx.strokeStyle = 'rgba(34, 21, 9, 0.65)';
ctx.lineWidth = 8;
ctx.stroke();
ctx.restore();

// 5. LEFT STONE VERTICAL ACTION HISTORY GROOVE
const hx = W * 0.136;
const hy = H * 0.255;
const hw = W * 0.042;
const hh = H * 0.49;
ctx.save();
roundRect(hx, hy, hw, hh, 16);
const hGrad = ctx.createLinearGradient(hx, hy, hx + hw, hy);
hGrad.addColorStop(0, '#3a2b1d');
hGrad.addColorStop(0.5, '#251a10');
hGrad.addColorStop(1, '#4a3826');
ctx.fillStyle = hGrad;
ctx.fill();
ctx.strokeStyle = '#9e835a';
ctx.lineWidth = 5;
ctx.stroke();
ctx.restore();

// 6. RIGHT STONE END-TURN OVAL SOCKET
const ex = W * 0.807;
const ey = H * 0.486;
ctx.save();
roundRect(W * 0.76, ey - 56, W * 0.11, 112, 56);
const bridgeGrad = ctx.createLinearGradient(0, ey - 56, 0, ey + 56);
bridgeGrad.addColorStop(0, '#8d795b');
bridgeGrad.addColorStop(0.5, '#695840');
bridgeGrad.addColorStop(1, '#453827');
ctx.fillStyle = bridgeGrad;
ctx.fill();
ctx.strokeStyle = '#2d2114';
ctx.lineWidth = 5;
ctx.stroke();

roundRect(ex - 108, ey - 46, 216, 92, 46);
ctx.fillStyle = '#241a10';
ctx.fill();
ctx.strokeStyle = '#b99356';
ctx.lineWidth = 5;
ctx.stroke();
ctx.restore();

// 7. RIGHT WOODEN DECK GROOVES + 3D STACKED CARD-BACKS
function drawDeckGroove(gx, gy, gw, gh) {
  ctx.save();
  roundRect(gx, gy, gw, gh, 14);
  ctx.fillStyle = '#241409';
  ctx.fill();
  ctx.strokeStyle = '#8f6938';
  ctx.lineWidth = 4;
  ctx.stroke();

  const layers = 8;
  for (let i = 0; i < layers; i++) {
    const offset = (layers - 1 - i) * 3;
    roundRect(gx + 10, gy + 10 + offset, gw - 20, gh - 20 - layers * 2.4, 8);
    ctx.fillStyle = i === layers - 1 ? '#5e3514' : (i % 2 === 0 ? '#d8c298' : '#b89f72');
    ctx.fill();
    ctx.strokeStyle = '#38200b';
    ctx.lineWidth = 2;
    ctx.stroke();
  }
  const topY = gy + 10;
  const topH = gh - 20 - layers * 2.4;
  roundRect(gx + 14, topY + 4, gw - 28, topH - 8, 6);
  ctx.strokeStyle = '#d4a64a';
  ctx.lineWidth = 3;
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(gx + gw / 2, topY + topH / 2, 16, 0, Math.PI * 2);
  ctx.fillStyle = '#b87624';
  ctx.fill();
  ctx.strokeStyle = '#f2d07b';
  ctx.lineWidth = 2.5;
  ctx.stroke();
  ctx.restore();
}
drawDeckGroove(W * 0.822, H * 0.255, W * 0.048, H * 0.165);
drawDeckGroove(W * 0.822, H * 0.562, W * 0.048, H * 0.165);

// 8. FOUR SCULPTED HEARTHSTONE CORNER DIORAMAS
ctx.save();
const tlx = W * 0.155, tly = H * 0.068;
const mossTL = ctx.createRadialGradient(tlx + 65, tly + 45, 10, tlx + 65, tly + 45, 115);
mossTL.addColorStop(0, '#5a7d3a');
mossTL.addColorStop(0.7, '#3a5425');
mossTL.addColorStop(1, 'rgba(42, 62, 24, 0)');
ctx.fillStyle = mossTL;
ctx.beginPath();
ctx.ellipse(tlx + 65, tly + 50, 115, 72, -0.2, 0, Math.PI * 2);
ctx.fill();

roundRect(tlx + 12, tly + 18, 96, 68, 12);
ctx.fillStyle = '#7c7264';
ctx.fill();
ctx.strokeStyle = '#3b3329';
ctx.lineWidth = 4;
ctx.stroke();
ctx.beginPath();
ctx.moveTo(tlx - 2, tly + 24);
ctx.quadraticCurveTo(tlx + 60, tly - 22, tlx + 124, tly + 24);
ctx.lineTo(tlx + 110, tly + 36);
ctx.lineTo(tlx + 10, tly + 36);
ctx.closePath();
const roofGrad = ctx.createLinearGradient(tlx, tly - 15, tlx, tly + 36);
roofGrad.addColorStop(0, '#c7482a');
roofGrad.addColorStop(1, '#7a2514');
ctx.fillStyle = roofGrad;
ctx.fill();
ctx.strokeStyle = '#3b150c';
ctx.lineWidth = 3.5;
ctx.stroke();
ctx.beginPath();
ctx.arc(tlx + 60, tly + 56, 18, 0, Math.PI * 2);
const bellGrad = ctx.createRadialGradient(tlx + 54, tly + 50, 3, tlx + 60, tly + 56, 18);
bellGrad.addColorStop(0, '#fff2ad');
bellGrad.addColorStop(0.6, '#d99c2b');
bellGrad.addColorStop(1, '#7a4d0c');
ctx.fillStyle = bellGrad;
ctx.fill();
ctx.strokeStyle = '#4a2e08';
ctx.lineWidth = 3;
ctx.stroke();
ctx.restore();

ctx.save();
const trx = W * 0.802, tryy = H * 0.082;
const lavaGlow = ctx.createRadialGradient(trx + 45, tryy + 38, 8, trx + 45, tryy + 38, 98);
lavaGlow.addColorStop(0, 'rgba(255, 138, 36, 0.85)');
lavaGlow.addColorStop(0.45, 'rgba(214, 62, 18, 0.4)');
lavaGlow.addColorStop(1, 'rgba(120, 24, 8, 0)');
ctx.fillStyle = lavaGlow;
ctx.beginPath();
ctx.arc(trx + 45, tryy + 38, 98, 0, Math.PI * 2);
ctx.fill();

ctx.beginPath();
ctx.ellipse(trx + 45, tryy + 44, 62, 44, 0, 0, Math.PI * 2);
ctx.fillStyle = '#473c38';
ctx.fill();
ctx.strokeStyle = '#241d1b';
ctx.lineWidth = 5;
ctx.stroke();
ctx.beginPath();
ctx.ellipse(trx + 45, tryy + 40, 34, 22, 0, 0, Math.PI * 2);
const emberG = ctx.createRadialGradient(trx + 45, tryy + 38, 4, trx + 45, tryy + 40, 34);
emberG.addColorStop(0, '#fff3b0');
emberG.addColorStop(0.5, '#ff7b00');
emberG.addColorStop(1, '#a61c00');
ctx.fillStyle = emberG;
ctx.fill();
ctx.restore();

ctx.save();
const blx = W * 0.155, bly = H * 0.825;
const mossBL = ctx.createRadialGradient(blx + 65, bly + 45, 12, blx + 65, bly + 45, 110);
mossBL.addColorStop(0, '#5a8038');
mossBL.addColorStop(0.75, '#354f21');
mossBL.addColorStop(1, 'rgba(34, 52, 20, 0)');
ctx.fillStyle = mossBL;
ctx.beginPath();
ctx.ellipse(blx + 65, bly + 48, 110, 68, 0.15, 0, Math.PI * 2);
ctx.fill();

for (const [ox, oy, rx, ry, col] of [
  [36, 48, 42, 30, '#807668'],
  [92, 62, 34, 24, '#6b6256'],
  [66, 26, 28, 22, '#968b7c'],
]) {
  ctx.beginPath();
  ctx.ellipse(blx + ox, bly + oy, rx, ry, 0.1, 0, Math.PI * 2);
  ctx.fillStyle = col;
  ctx.fill();
  ctx.strokeStyle = '#383028';
  ctx.lineWidth = 3.5;
  ctx.stroke();
}
ctx.restore();

ctx.save();
const brx = W * 0.805, bry = H * 0.82;
ctx.beginPath();
ctx.ellipse(brx + 42, bry + 44, 72, 52, -0.15, 0, Math.PI * 2);
ctx.fillStyle = '#857b6c';
ctx.fill();
ctx.strokeStyle = '#3d342a';
ctx.lineWidth = 5;
ctx.stroke();
ctx.beginPath();
ctx.ellipse(brx + 42, bry + 44, 54, 38, -0.15, 0, Math.PI * 2);
const waterG = ctx.createRadialGradient(brx + 32, bry + 34, 5, brx + 42, bry + 44, 56);
waterG.addColorStop(0, '#9be8ff');
waterG.addColorStop(0.5, '#2b8fd9');
waterG.addColorStop(1, '#12497a');
ctx.fillStyle = waterG;
ctx.fill();
ctx.strokeStyle = 'rgba(255, 255, 255, 0.55)';
ctx.lineWidth = 3;
ctx.beginPath();
ctx.arc(brx + 30, bry + 36, 18, 0.2, 1.8);
ctx.stroke();
ctx.restore();

// 9. HAMMERED BRASS CORNER RIVETS ON WOODEN FRAME
for (const [rx, ry] of [
  [bx + 30, by + 30],
  [bx + bw - 30, by + 30],
  [bx + 30, by + bh - 30],
  [bx + bw - 30, by + bh - 30],
]) {
  ctx.save();
  ctx.beginPath();
  ctx.arc(rx, ry, 14, 0, Math.PI * 2);
  const rv = ctx.createRadialGradient(rx - 4, ry - 4, 2, rx, ry, 14);
  rv.addColorStop(0, '#ffefb8');
  rv.addColorStop(0.6, '#c79338');
  rv.addColorStop(1, '#5e3c10');
  ctx.fillStyle = rv;
  ctx.fill();
  ctx.strokeStyle = '#2e1b08';
  ctx.lineWidth = 3;
  ctx.stroke();
  ctx.restore();
}

window.__RENDER_DONE = true;
</script>
</body>
</html>`;

const browser = await chromium.launch({
  headless: true,
  executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
});
const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
await page.setContent(html, { waitUntil: 'load' });
await page.waitForFunction(() => window.__RENDER_DONE === true);
await page.screenshot({ path: OUT_PATH, type: 'jpeg', quality: 92 });
await browser.close();
console.log('Saved crisp Hearthstone board to', OUT_PATH, fs.statSync(OUT_PATH).size, 'bytes');
