// Read Markdown from the checkout so the website and the repository share one source.
import {copyFile, mkdir, readFile, readdir, realpath, stat} from 'node:fs/promises';
import {dirname, join, posix, relative, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {decodeHTML, escapeAttribute} from 'entities';
import GithubSlugger, {slug} from 'github-slugger';
import {marked, Renderer} from 'marked';
import sanitizeHtml from 'sanitize-html';

const root = fileURLToPath(new URL('../', import.meta.url));
const repo = 'https://github.com/bherbruck/toolsite';
const rawRepo = 'https://raw.githubusercontent.com/bherbruck/toolsite/main/';
const image = /\.(?:png|jpe?g|gif|webp|avif|svg)$/i;

async function sources() {
  const routes = new Map([['docs/README.md', '/']]);
  for (const file of (await readdir(join(root, 'docs'))).sort()) {
    if (file.endsWith('.md') && file !== 'README.md') {
      routes.set('docs/' + file, '/' + file.slice(0, -3) + '/');
    }
  }
  routes.set('deploy/README.md', '/deploy/');
  routes.set('deploy/workers.md', '/deploy/workers/');
  const directories = await readdir(join(root, 'deploy'), {withFileTypes: true});
  for (const directory of directories.sort((a, b) => a.name.localeCompare(b.name))) {
    if (!directory.isDirectory()) continue;
    const file = 'deploy/' + directory.name + '/README.md';
    if ((await stat(join(root, file), {throwIfNoEntry: false}))?.isFile()) {
      routes.set(file, '/deploy/' + directory.name + '/');
    }
  }
  return routes;
}

function text(html) {
  return decodeHTML(sanitizeHtml(html, {allowedTags: [], allowedAttributes: {}})).replace(/\s+/g, ' ').trim();
}

class DocsRenderer extends Renderer {
  headings = [];

  // Markdown owns the markup. Code fences still display literal HTML.
  html() { return ''; }

  heading({depth, tokens}) {
    const inner = this.parser.parseInline(tokens);
    const label = text(inner);
    const id = this.slugger.slug(label);
    this.headings.push({depth, id, text: label});
    return '<h' + depth + ' id="' + escapeAttribute(id) + '">' + inner + '</h' + depth + '>\n';
  }

  slugger = new GithubSlugger();

  table(token) {
    return '<div class="table-wrap">' + super.table(token) + '</div>\n';
  }
}

const policy = {
  allowedTags: [...sanitizeHtml.defaults.allowedTags, 'img', 'del', 'input'],
  allowedAttributes: {
    a: ['href', 'title'],
    img: ['src', 'alt', 'title'],
    input: ['type', 'disabled', 'checked'],
    ol: ['start'],
    th: ['align'],
    td: ['align'],
    ...Object.fromEntries([1, 2, 3, 4, 5, 6].map(n => ['h' + n, ['id']])),
  },
  allowedClasses: {code: ['language-*'], div: ['table-wrap']},
  allowedSchemes: ['https', 'http', 'mailto'],
  allowedSchemesByTag: {img: ['https', 'http']},
  allowProtocolRelative: false,
};

async function render(source, path, routes, copy) {
  let markdown = await readFile(join(root, source), 'utf8');
  const tokens = marked.lexer(markdown, {gfm: true});
  const renderer = new DocsRenderer();
  await Promise.all(marked.walkTokens(tokens, async token => {
    if (token.type !== 'link' && token.type !== 'image') return;
    let href = decodeHTML(token.href).trim();
    if (token.type === 'image' && href.startsWith(rawRepo)) {
      href = '/' + href.slice(rawRepo.length);
    }
    if (!href || /^(?:[a-z][\w+.-]*:|\/\/)/i.test(href)) return;
    const [raw, query = '', hash = ''] = href.match(/^([^?#]*)(\?[^#]*)?(#.*)?$/s).slice(1);
    const suffix = query + (hash ? '#' + slug(decodeURIComponent(hash.slice(1))) : '');
    if (!raw) {
      token.href = suffix;
      return;
    }
    if (raw.startsWith('/') && [...routes.values()].includes(raw)) {
      token.href = raw + suffix;
      return;
    }
    const file = posix.join(raw.startsWith('/') ? '.' : posix.dirname(source), decodeURIComponent(raw));
    if (file === '..' || file.startsWith('../') || file.includes('\\') || posix.isAbsolute(file)) {
      throw new Error('Invalid repository link in ' + source + ': ' + raw);
    }
    const route = routes.get(file) ?? routes.get(posix.join(file, 'README.md'));
    if (route) {
      token.href = route + suffix;
    } else if (image.test(file)) {
      token.href = (await copy(file)) + query + hash;
    } else {
      const tree = file.endsWith('/') || (await stat(join(root, file), {throwIfNoEntry: false}))?.isDirectory();
      token.href = repo + (tree ? '/tree/main/' : '/blob/main/') + file + query + hash;
    }
  }));

  // The agent gets the same instructions as the reader, with absolute
  // destinations so a client can follow them outside the checkout.
  if (source === 'docs/agent-setup.md') {
    marked.walkTokens(tokens, token => {
      if (token.type !== 'link' || !token.raw.includes('](')) return;
      const url = new URL(token.href, 'https://docs.toolsite.ai/agent-setup/');
      if (url.protocol !== 'https:') throw new Error('Expected HTTPS in agent instructions');
      const label = token.raw.slice(0, token.raw.indexOf('](') + 2);
      markdown = markdown.replaceAll(token.raw, () => label + url.href + ')');
    });
  }
  const html = sanitizeHtml(marked.parser(tokens, {renderer, gfm: true}), policy);
  const headings = renderer.headings;
  const title = headings.find(h => h.depth === 1)?.text;
  if (!title) throw new Error('Missing document title in ' + source);
  // Skip the link bars at the top of the index and the reference.
  const intro = tokens.find(t => t.type === 'paragraph' && t.tokens.some(
    part => part.type === 'text' && /[a-z]/i.test(part.text)
  ));
  const paragraph = intro ?? tokens.find(t => t.type === 'paragraph');
  const summary = paragraph ? text(marked.parser([paragraph])) : title;
  const description = summary.length > 175 ? summary.slice(0, 174).replace(/\s+\S*$/, '') + '…' : summary;
  return {path, source, title, description, headings, html, markdown};
}

export async function loadDocs(outDir) {
  const routes = await sources();
  const copies = new Map();
  async function copy(file) {
    const original = await realpath(join(root, file));
    if (relative(root, original).startsWith('..') || !image.test(original)) {
      throw new Error('Image outside documentation source: ' + file);
    }
    const destination = resolve(outDir, 'media', file);
    await mkdir(dirname(destination), {recursive: true});
    await copyFile(original, destination);
    return '/media/' + file;
  }
  function copyOnce(file) {
    if (!copies.has(file)) copies.set(file, copy(file));
    return copies.get(file);
  }
  return Promise.all([...routes].map(([source, path]) => render(source, path, routes, copyOnce)));
}
