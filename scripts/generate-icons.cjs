const fs = require("node:fs");
const path = require("node:path");
const { Resvg } = require("@resvg/resvg-js");

const directory = path.resolve(__dirname, "../static/icons");
const source = fs.readFileSync(path.join(directory, "fnine.svg"), "utf8");
for (const size of [192, 512]) {
  for (const maskable of [false, true]) {
    const svg = maskable ? source.replace('rx="104"', 'rx="0"') : source;
    const renderer = new Resvg(svg, { fitTo: { mode: "width", value: size } });
    fs.writeFileSync(path.join(directory, `icon-${size}${maskable ? "-maskable" : ""}.png`), renderer.render().asPng());
  }
}

if (process.argv.includes("--preview")) {
  const embed = function (svg) { return "data:image/svg+xml;base64," + Buffer.from(svg).toString("base64"); };
  const image = function (svg, x, y, size) { return `<image href="${embed(svg)}" x="${x}" y="${y}" width="${size}" height="${size}"/>`; };
  const mono = fs.readFileSync(path.join(directory, "fnine-monochrome.svg"), "utf8");
  const mask = source.replace('rx="104"', 'rx="0"');
  const board = `<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="832" viewBox="0 0 1120 832">
    <defs><clipPath id="circle"><circle cx="868" cy="176" r="96"/></clipPath></defs>
    <rect width="1120" height="832" fill="#F5F0E5"/>
    <rect x="32" y="288" width="480" height="400" rx="16" fill="#172F2A"/>
    ${image(source, 32, 32, 192)} ${image(source, 264, 32, 32)} ${image(source, 336, 32, 16)}
    ${image(mono, 400, 32, 192)} ${image(mono, 616, 32, 32)} ${image(mono, 688, 32, 16)}
    <g clip-path="url(#circle)">${image(mask, 772, 80, 192)}</g>
    ${image(mono.replace('color="#244B43"', 'color="#F5F0E5"'), 64, 320, 192)}
    ${image(source, 288, 320, 192)} ${image(source, 560, 288, 512)}
  </svg>`;
  const preview = path.resolve(__dirname, "../target/brand-preview.png");
  fs.mkdirSync(path.dirname(preview), { recursive: true });
  fs.writeFileSync(preview, new Resvg(board).render().asPng());
}
