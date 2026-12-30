import assert from 'node:assert/strict';
import {copyFile, mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {test} from 'node:test';
import {pathToFileURL} from 'node:url';
import {loadDocs} from './content.mjs';

async function temporary(t, parent = tmpdir()) {
  const dir = await mkdtemp(join(parent, 'toolsite-content-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  return dir;
}

test('documents link to rendered pages, GitHub files and local assets', async t => {
  const output = await temporary(t);
  const docs = await loadDocs(output);
  const byPath = new Map(docs.map(doc => [doc.path, doc]));
  assert.equal(byPath.size, docs.length);
  const connect = byPath.get('/plugins/').markdown;
  assert.match(connect, /Connect AI → Copy URL/);
  assert.match(connect, /Add custom MCP server/);
  assert.match(connect, /Add custom connector/);
  for (const path of ['/plugins/', '/getting-started/']) {
    assert.match(byPath.get(path).markdown, /Add to Claude/);
    assert.match(byPath.get(path).markdown, /Add to ChatGPT/);
    assert.match(byPath.get(path).markdown, /Copy URL/);
    assert.doesNotMatch(byPath.get(path).markdown, /toolsite\.zip|\/integrations\/|download[^\n]*plugin/i);
  }
  const setup = byPath.get('/agent-setup/').markdown;
  assert.ok(setup.includes('https://docs.toolsite.ai/getting-started/#connect-your-assistant'));
  assert.ok(setup.includes('https://github.com/bherbruck/toolsite/blob/main/deploy/docker/compose.yml'));
  assert.ok(setup.includes('docker compose -f deploy/docker/compose.yml up -d --wait'));
  assert.doesNotMatch(setup, /\]\((?!https:\/\/)/);
  assert.doesNotMatch(setup, /<script/i);
  assert.equal(byPath.get('/').source, 'docs/README.md');
  assert.equal(byPath.get('/deploy/').source, 'deploy/README.md');
  assert.equal(byPath.get('/deploy/helm/').source, 'deploy/helm/README.md');
  assert.equal(byPath.get('/deploy/workers/').source, 'deploy/workers.md');
  assert.match(byPath.get('/').html, /<div class="table-wrap"><table>/);
  assert.ok(byPath.get('/').html.includes('github.com/bherbruck/toolsite/tree/main/examples/orders/'));
  assert.ok(byPath.get('/').html.includes('github.com/bherbruck/toolsite/blob/main/templates/guide.md'));
  assert.ok(byPath.get('/reference/').html.includes('class="language-'));
  for (const doc of docs) {
    assert.ok(doc.title && doc.description);
    assert.match(doc.path, /^\/(?:[^/]+\/)*$/);
    assert.equal(doc.title, doc.headings.find(h => h.depth === 1).text);
    assert.equal(new Set(doc.headings.map(h => h.id)).size, doc.headings.length);
    for (const {id, depth} of doc.headings) {
      assert.ok(doc.html.includes('<h' + depth + ' id="' + id + '">'), doc.source + '#' + id);
    }
    for (const [, link] of doc.html.matchAll(/href="([/#][^"]*)"/g)) {
      const url = new URL(link, 'https://docs.example.org' + doc.path);
      const destination = byPath.get(url.pathname);
      assert.ok(destination, doc.source + ' links to ' + link);
      if (url.hash) {
        const id = decodeURIComponent(url.hash.slice(1));
        assert.ok(destination.headings.some(h => h.id === id), doc.source + ' links to ' + link);
      }
    }
    for (const [, file] of doc.html.matchAll(/<img src="\/media\/([^"]+)"/g)) {
      assert.deepEqual(await readFile(join(output, 'media', file)), await readFile(join(import.meta.dirname, '..', file)));
    }
  }
  for (const path of ['/support/', '/privacy/', '/terms/']) {
    assert.ok(byPath.has(path), path + ' is required for connector listings');
    assert.match(byPath.get(path).html, /href="mailto:support@toolsite\.ai"/);
  }
  assert.match(byPath.get('/getting-started/').html, /src="\/media\/docs\/images\/coffee.png"/);
});

test('GitHub heading IDs disambiguate repeated titles and raw markup stays inert', async t => {
  // Give the loader a separate checkout without touching the real Markdown.
  const root = await temporary(t, import.meta.dirname);
  for (const dir of ['docs', 'deploy', 'website']) await mkdir(join(root, dir));
  await copyFile(join(import.meta.dirname, 'content.mjs'), join(root, 'website/content.mjs'));
  await writeFile(join(root, 'docs/README.md'), [
    '# A **test**', '', 'Hello world.', '', '## Café & `tea`!', '', '## Café & tea!', '',
    '[Jump](#Café--tea-1)', '', '[unsafe](javascript:alert%281%29)', '',
    '<script>alert("raw")</script>', '', '<img src="x" onerror="alert(1)">', '',
    '~~~html', '<script>shown as code</script>', '~~~',
  ].join('\n'));
  await writeFile(join(root, 'deploy/README.md'), '# Deploy');
  await writeFile(join(root, 'deploy/workers.md'), '# Workers');
  const fixture = await import(pathToFileURL(join(root, 'website/content.mjs')));
  const [index] = await fixture.loadDocs(join(root, 'output'));
  assert.equal(index.title, 'A test');
  assert.equal(index.description, 'Hello world.');
  assert.deepEqual(index.headings.map(h => h.id), ['a-test', 'café--tea', 'café--tea-1']);
  assert.match(index.html, /href="#caf%C3%A9--tea-1"/);
  assert.doesNotMatch(index.html, /<script|onerror=|javascript:/i);
  assert.match(index.html, /&lt;script&gt;shown as code/);
});
