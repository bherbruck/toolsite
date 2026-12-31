// Shared by the three workspaces. User-provided strings go through esc before interpolation.
const app = document.body.dataset.app,
  esc = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => '&#' + c.charCodeAt(0) + ';');
const money = (n) => (n / 100).toLocaleString('en-US', { style: 'currency', currency: 'USD' });
const id = () => crypto.randomUUID();
const day = (n) =>
  new Date(Date.now() - new Date().getTimezoneOffset() * 60000 + 86400000 * n).toISOString().slice(0, 10);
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
const fields = (...pairs) => pairs.map(([label, input]) => '<label>' + label + input + '</label>').join('');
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
const workspaceName = document.title;
$('nav').insertAdjacentHTML(
  'afterbegin',
  '<button id="sections" aria-expanded="false" aria-controls="workspace" aria-label="Navigation">☰</button>',
);
document
  .querySelector('main')
  .insertAdjacentHTML(
    'beforebegin',
    '<aside id="workspace" aria-label="Workspace"><div class="eyebrow">Workspace</div><div id="pages"></div><div id="members"></div></aside>',
  );
function toggleSections(open) {
  $('sections').setAttribute('aria-expanded', String(open));
  $('workspace').classList.toggle('expanded', open);
}
$('sections').onclick = () => toggleSections(!$('workspace').classList.contains('expanded'));
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && $('workspace').classList.contains('expanded')) {
    toggleSections(false);
    $('sections').focus();
  }
});
$('pages').onclick = () => toggleSections(false);
const workIcons = {
  grid: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  chart: 'M3 3v18h18M7 16v-4m5 4V7m5 9V4',
  people:
    'M3 20v-2a5 5 0 0 1 5-5h2a5 5 0 0 1 5 5v2M13 7a4 4 0 1 1-8 0 4 4 0 1 1 8 0M16 4a3 3 0 0 1 0 6m2 4q3 1 3 6',
  box: 'M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10M7.5 4.5l9 5',
  list: 'M4 5h16v15H4zM4 10h16M4 15h16M9 5v15',
  invoice: 'M5 3h14v18l-3-2-4 2-4-2-3 2zM9 8h6m-6 5h4',
  board: 'M3 4h18v16H3zM9 4v16m6-16v16',
  gantt: 'M3 4v16h18M6 6h7m-3 5h8m-4 5h6',
  scan: 'M3 8V3h5m8 0h5v5M3 16v5h5m8 0h5v-5M7 8v8m4-8v8m2-8v8m4-8v8',
  history: 'M3 4v6h6M3 10a9 9 0 1 1 2 8m7-11v5l3 2',
  journal: 'M3 4h7l2 2 2-2h7v15h-7l-2 2-2-2H3zM12 6v14',
  orders: 'M2 4h3l3 12h10l3-9H6M10 20h.2m6.8 0h.2',
  balance: 'M12 3v18m-5 0h10M3 6h18M6 6l-4 9h8L6 6m12 0-4 9h8z',
};
function workspaceNav(items, current) {
  if (app !== 'planner') workspaceMembers();
  const icons = {
    labels: 'scan',
    reconcile: 'balance',
    projects: 'grid',
    invoices: 'invoice',
    customers: 'people',
    profit: 'chart',
    trial: 'list',
    team: 'people',
    workload: 'people',
    events: 'history',
    stock: 'box',
    inventory: 'box',
    catalog: 'box',
    items: 'box',
    timeline: 'gantt',
    kanban: 'board',
    purchases: 'orders',
    reports: 'chart',
    tasks: 'list',
  };
  $('pages').innerHTML = items
    .map(([key, label, icon]) => {
      if (key === current) document.title = label + ' · ' + workspaceName;
      const path = workIcons[icons[key]] || workIcons[key] || workIcons[icon] || workIcons.grid;
      return (
        '<a href="#' +
        esc(key) +
        '" ' +
        (key === current ? 'aria-current="page"' : '') +
        '><svg viewBox="0 0 24 24" aria-hidden="true"><path d="' +
        path +
        '"/></svg>' +
        esc(label) +
        '</a>'
      );
    })
    .join('');
}
$('connect').onclick = () => {
  const endpoint = location.origin + '/p/' + app + '/mcp';
  modal(
    'Connect AI',
    '<p>Add this MCP URL in your assistant and sign in to your demo account. The tool reads your saved ' +
      (app === 'planner' ? 'project board' : app === 'ledger' ? 'journal entries' : 'stock movements') +
      '. For the current workspace, request board ' +
      state.board +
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
      notice('Workspace updated.');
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
    subscribe();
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
    name,
    rows.map((row) => row.map(clean)),
  );
}
function workspaceMembers() {
  const label = state.mine ? 'My workspace' : 'Shared workspace';
  $('members').innerHTML =
    '<div class="eyebrow">' +
    label +
    '</div>' +
    (state.boards.length > 1
      ? '<select id="space" aria-label="Switch workspace">' +
        state.boards
          .map(
            (b) =>
              '<option value="' +
              b.id +
              '" ' +
              (b.id === state.board ? 'selected' : '') +
              '>' +
              esc(b.mine ? 'My workspace' : b.name + ' · #' + b.id) +
              '</option>',
          )
          .join('') +
        '</select>'
      : '') +
    '<button id="share">Members (' +
    state.people.length +
    ')</button><button id="joinSpace">Join workspace</button>';
  if ($('space')) $('space').onchange = () => switchSpace(+$('space').value);
  $('share').onclick = () => {
    modal(
      'Workspace members',
      '<p>Members can see and add records in this ' +
        esc(workspaceName) +
        ' workspace. Only share demo data with people you trust.</p><ul>' +
        state.people
          .map((p) => '<li>' + esc(p.name) + ' #' + p.id + (p.id === state.me ? ' (you)' : '') + '</li>')
          .join('') +
        '</ul>' +
        (state.mine
          ? '<button type="button" id="invite">Create invite code</button><div id="inviteResult"></div>'
          : ''),
      'Done',
      () => {},
    );
    if (state.mine)
      $('invite').onclick = async () => {
        const out = $('inviteResult');
        try {
          const reply = await api('invite', { board: state.board });
          out.innerHTML =
            '<input readonly aria-label="Invite code" value="' +
            esc(reply.code) +
            '"><p>Send this code to your teammate. It expires in one hour and replaces the previous code.</p>';
          out.querySelector('input').select();
        } catch (e) {
          out.textContent = e.message;
        }
      };
  };
  $('joinSpace').onclick = () =>
    modal(
      'Join workspace',
      '<p>Your demo username will be visible to members. Your private records stay separate.</p>' +
        fields(['Invite code', '<input required name="code" autocomplete="off">']),
      'Join',
      async (f) => {
        const result = await api('join', { code: f.code.trim() });
        await switchSpace(result.board);
      },
    );
}
async function switchSpace(board) {
  if (busy) return;
  if (app === 'stockroom') {
    stopCamera();
    lastSku = '';
  }
  await start(board);
  toggleSections(false);
}
