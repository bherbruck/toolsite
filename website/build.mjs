import { cp, mkdir, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { loadDocs } from "./content.mjs";
import { landing } from "./landing.mjs";

const root = dirname(fileURLToPath(import.meta.url));
const www = join(root, "dist/site");
const docs = join(root, "dist/docs");
const local = process.argv.includes("--local");
const siteUrl = local ? "http://localhost:8080" : "https://toolsite.ai";
const docsUrl = local ? "http://localhost:8081" : "https://docs.toolsite.ai";
const repo = "https://github.com/bherbruck/toolsite";
const esc = v => v.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
const arrow = '<span aria-hidden="true">↗</span>';
const logo = '<img src="/brand/icon.svg" width="34" height="34" alt=""><img src="/brand/wordmark.svg" width="114" height="23" alt="Toolsite">';
function page({title, description, body, path="/" , guide=false}) {
  const origin = guide ? docsUrl : siteUrl;
  return `<!doctype html>
<html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(title)}</title><meta name="description" content="${esc(description)}">
<link rel="canonical" href="${origin + path}"><meta property="og:title" content="${esc(title)}">
<meta property="og:description" content="${esc(description)}"><meta property="og:image" content="${origin}/brand/social.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/brand/icon.svg"><link rel="preload" as="font" href="/brand/Inter-latin.woff2" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/style.css"><script src="/site.js" defer></script>
</head><body class="${guide ? 'docs' : 'home'}">
<a class="skip" href="#main">Skip to content</a>
<header><nav aria-label="Main" class="wrap">
<a class="logo" href="${siteUrl}/">${logo}</a>
${guide ? `<a class="docs-name" href="/">Docs</a><button class="search" data-search>Search <kbd>/</kbd></button><button class="toggle" aria-expanded="false" aria-controls="guide-nav">Menu</button>`
: `<a class="nav-extra" href="#examples">Examples</a><a href="${docsUrl}/">Docs</a>`}
<a class="github" href="${repo}">GitHub ${arrow}</a>
${guide ? "" : `<a class="button small" href="${docsUrl}/getting-started/">Get started ${arrow}</a>`}
</nav></header>
${body}
<footer><div class="wrap"><a class="logo" href="${siteUrl}/">${logo}</a>
<a href="${docsUrl}/">Docs</a><a href="${repo}">GitHub</a><a href="${repo}/blob/main/LICENSING.md">License</a></div></footer>
</body></html>`;
}
for (const out of [www, docs]) {
  await mkdir(join(out, "brand"), {recursive:true});
  for (const asset of ["brand/wordmark.svg","brand/icon.svg","brand/social.png","fonts/Inter-latin.woff2","fonts/Inter-OFL.txt"]) {
    await cp(join(root,"../assets",asset), join(out,"brand",asset.split("/")[1]));
  }
  for (const name of ["style.css","site.js","_headers"]) await cp(join(root,name),join(out,name));
}
await cp(join(root,"../assets/brand/stack.svg"),join(www,"brand/stack.svg"));
for (const name of ["orders","coffee","apps"]) await cp(join(root,"../docs/images",name+".png"),join(www,name+".png"));
await writeFile(join(www,"index.html"),page({
  title:"Toolsite · Talk apps into existence.",
  description:"Build internal apps in a conversation with your AI assistant. Give everyone at work one place to find them, with sign-in and permissions managed by IT.",
  body:landing({docsUrl,repo,arrow})
}));
// Only publish the reviewed, site-neutral archives. Team builds can contain private hostnames.
for (const client of ["chatgpt", "claude", "google"]) {
  const folder = join(www, "integrations", client);
  await mkdir(folder, {recursive:true});
  await cp(join(root, "../integrations", client, "toolsite.zip"), join(folder, "toolsite.zip"));
}
await cp(join(root, "../integrations/google/antigravity/skills/toolsite/SKILL.md"), join(www, "integrations/google/SKILL.md"));
const guides = await loadDocs(docs);
const setup = guides.find(g => g.source === 'docs/agent-setup.md');
await writeFile(join(www, 'start.md'), setup.markdown);
const groups = [
  ["Start here",["/","Overview"],["/getting-started/","Build your first app"],["/agent-setup/","Set up with an agent"],["/plugins/","Assistant plugins"]],
  ["Deploy",["/deploy/","Choose a platform"],["/deploy/railway/","Railway"],["/deploy/vercel/","Vercel"],["/deploy/helm/","Kubernetes"],["/deploy/workers/","Worker pools"]],
  ["Run a site",["/builders/","Server-side builds"],["/isolation/","App isolation"],["/backup/","Backups"],["/monitoring/","Monitoring"],["/releases/","Releases"]],
  ["Develop",["/reference/","Full reference"]]
];
const listed = new Map(groups.flatMap(([, ...items])=>items));
const links = new Set(guides.map(g=>g.path));
for (const path of listed.keys()) if (!links.has(path)) throw Error("Missing page "+path);
for (const g of guides) if (!listed.has(g.path)) groups.at(-1).push([g.path,g.title]);
const index = [];
for (const g of guides) {
  const label = listed.get(g.path) || g.title;
  const navigation = groups.map(([group,...items])=>`<h2>${group}</h2>`+items.map(([path,text])=>
    `<a href="${path}" ${g.path===path?'aria-current="page"':''}>${esc(text)}</a>`).join("")).join("");
  const headings = g.headings.filter(h=>h.depth===2 || h.depth===3);
  index.push([g.path,label,g.title]);
  for (const h of g.headings.filter(h=>h.depth>1)) index.push([g.path+"#"+h.id,label,h.text]);
  const contents = headings.map(h=>`<a class="level-${h.depth}" href="#${esc(h.id)}">${esc(h.text)}</a>`).join("");
  const body=`<div class="docs-layout wrap"><nav id="guide-nav" aria-label="Guides">${navigation}</nav>
  <main id="main"><article>${g.html}</article>
  <a class="edit" href="${repo}/edit/main/${g.source}">Edit this page on GitHub ${arrow}</a></main>
  <aside>${contents?'<h2>On this page</h2>':''}${contents}</aside></div>
  <dialog aria-label="Search documentation"><form method="dialog"><input type="search" aria-label="Search by topic" placeholder="Search guides and headings" autofocus><button>Close</button></form><div id="results"></div></dialog>`;
  const folder=join(docs,g.path);
  await mkdir(folder,{recursive:true});
  await writeFile(join(folder,"index.html"), page({...g, title:g.title+" · Toolsite Docs",body,guide:true}));
}
await writeFile(join(docs,"search.json"),JSON.stringify(index));
for(const [out,base,paths] of [[www,siteUrl,["/"]],[docs,docsUrl,[...links]]]) {
  await writeFile(join(out,"sitemap.xml"),`<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${paths.map(p=>"<url><loc>"+base+p+"</loc></url>").join("")}</urlset>`);
  await writeFile(join(out,"robots.txt"),"User-agent: *\nAllow: /\nSitemap: "+base+"/sitemap.xml\n");
  await writeFile(join(out,"404.html"),page({title:"Page not found · Toolsite",description:"Page not found",path:"/404.html",body:`<main id="main" class="wrap missing"><h1>Page not found</h1><a href="/">Return home →</a></main>`}));
}
console.log("Built the homepage and %d documentation pages.",guides.length);
