// Shared by the three workspaces. User-provided strings go through esc before interpolation.
const app = document.body.dataset.app,
  esc = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => '&#' + c.charCodeAt(0) + ';');
const money = (n) => (n / 100).toLocaleString('en-US', { style: 'currency', currency: 'USD' });
const id = () => crypto.randomUUID();
const day = (n) =>
  new Date(Date.now() - new Date().getTimezoneOffset() * 60000 + 86400000 * n)
    .toISOString()
    .slice(0, 10);
const plus = (s, n) => new Date(Date.parse(s) + 86400000 * n).toISOString().slice(0, 10);
const short = (s) =>
  new Date(s + 'T12:00:00').toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
const dateField = (v = day(0)) =>
  '<input type="date" name="date" min="2000-01-01" max="2100-12-31" required value="' + v + '">';
const moneyField = (name = 'amount', min = 0.01, max = 10000000) =>
  '<input type="number" step="0.01" min="' +
  min +
  '" max="' +
  max +
  '" required name="' +
  name +
  '" placeholder="0.00">';
const fields = (...pairs) =>
  pairs.map(([label, input]) => '<label>' + label + input + '</label>').join('');
const getForm = (el) => Object.fromEntries(new FormData(el));
let state,
  busy = false,
  watch,
  refreshSoon = false,
  interacting = false;
const form = $('edit'),
  dlg = $('modal');
$('nav').innerHTML =
  '<a href="/">← Apps</a><span class="brand"><img alt="" src="/icon/' +
  app +
  '">' +
  document.title +
  '</span><span class="grow"></span><small id="saveState"></small><button id="connect">Connect AI</button><a href="/account">Account</a>';
$('connect').onclick = () => {
  const endpoint = location.origin + '/p/' + app + '/mcp';
  modal(
    'Connect AI',
    '<p>Add this MCP URL in your assistant and sign in to your demo account. The tool reads your saved ' +
      (app === 'planner' ? 'project board' : app === 'ledger' ? 'journal entries' : 'stock movements') +
      '. Use sample data only.</p><input aria-label="MCP URL" readonly value="' +
      esc(endpoint) +
      '">',
    'Copy URL',
    async () => {
      try {
        await navigator.clipboard.writeText(endpoint);
        notice('URL copied.');
      } catch {
        form.querySelector('input').select();
        throw Error('Select and copy the address above.');
      }
    },
  );
};
function modal(title, body, confirm, submit, extra = '') {
  form.innerHTML =
    '<div class="row"><h2>' +
    esc(title) +
    '</h2><button class="close" type="button" aria-label="Close">×</button></div>' +
    body +
    '<p role="alert" class="bad" id="warn"></p><div class="actions">' +
    extra +
    '<span class="grow"></span><button class="primary">' +
    confirm +
    '</button></div>';
  form.querySelector('.close').onclick = () => dlg.close();
  form.onsubmit = async (e) => {
    e.preventDefault();
    const button = e.submitter;
    if (button) button.disabled = true;
    try {
      await submit(getForm(form));
      dlg.close();
    } catch (error) {
      $('warn').textContent = error.message;
    } finally {
      if (button) button.disabled = false;
    }
  };
  if (!dlg.open) dlg.showModal();
}
function notice(message, err = false) {
  $('message').textContent = message;
  $('message').className = err ? 'error' : '';
  window.clearTimeout(notice.timeout);
  if (!err) notice.timeout = setTimeout(() => ($('message').textContent = ''), 3500);
}
async function api(path, data) {
  const r = await fetch(
    './api/' + path,
    data
      ? { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data) }
      : { cache: 'no-store' },
  );
  const v = await r.json().catch(() => null);
  if (!r.ok || !v) {
    let error = Error(v?.error || 'Could not load your workspace. Refresh to sign in again.');
    error.status = r.status;
    throw error;
  }
  return v;
}
async function save(doc) {
  if (busy) throw Error('Wait for the previous edit to finish.');
  busy = true;
  $('saveState').textContent = 'Saving…';
  try {
    const r = await api('save', { board: state.board, rev: state.rev, doc });
    state.doc = doc;
    state.rev = r.rev;
    render();
    $('saveState').textContent = 'Saved';
  } catch (e) {
    $('saveState').textContent = 'Not saved';
    if (e.status === 409) refreshSoon = true;
    throw e;
  } finally {
    busy = false;
    resume();
  }
}
function resume() {
  if (!busy && !dlg.open && !interacting && refreshSoon) {
    refreshSoon = false;
    sync();
  }
}
dlg.onclose = resume;
async function sync() {
  if (busy || dlg.open || interacting) {
    refreshSoon = true;
    return;
  }
  const old = state;
  try {
    const next = await api('state?board=' + old.board);
    if (state !== old || next.rev < state.rev) return;
    if (busy || dlg.open || interacting) {
      refreshSoon = true;
      return;
    }
    if (next.rev !== state.rev || next.people.length !== state.people.length) {
      state = next;
      render();
      notice('Board updated.');
    }
  } catch (e) {
    notice(e.message, true);
  }
}
function subscribe() {
  if (watch) {
    watch.onclose = null;
    watch.close();
  }
  const url = new URL('./live/ws?board=' + state.board, location.href);
  url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  watch = new WebSocket(url);
  watch.onmessage = () => sync();
  watch.onopen = () => ($('saveState').textContent = 'Live');
  watch.onclose = () => {
    $('saveState').textContent = 'Reconnecting';
    setTimeout(() => {
      if (watch.readyState === 3) subscribe();
    }, 3500);
  };
}
async function start(board) {
  try {
    if (busy) return;
    const next = await api('state' + (board ? '?board=' + board : ''));
    state = next;
    if (!state.doc) await save(seed());
    else render();
    $('saveState').textContent = 'Saved';
    if (app === 'planner') subscribe();
  } catch (e) {
    notice(e.message, true);
  }
}
function download(name, rows) {
  const clean = (v) => {
    let s = String(v);
    if (typeof v === 'string' && /^[\s=+@-]/.test(s)) s = "'" + s;
    return '"' + s.replaceAll('"', '""') + '"';
  };
  csv(
    name + '.csv',
    rows.map((row) => row.map(clean)),
  );
}
