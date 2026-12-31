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
const workspaceName = document.title;
const workIcons = {
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0M15 15l6 6',
  menu: 'M3 6h18M3 12h18M3 18h18',
  down: 'M6 9l6 6 6-6',
  arrow: 'M4 12h16m-7-7 7 7-7 7',
  add: 'M12 5v14M5 12h14',
  edit: 'M4 16L17 3l4 4-13 13-5 1zM14 6l4 4',
  connect: 'M10 14a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-2 2M14 10a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l2-2',
  download: 'M5 15v5h14v-5M12 3v12m-5-5 5 5 5-5',
  user: 'M16 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0M4 21v-1a6 6 0 0 1 6-6h4a6 6 0 0 1 6 6v1',
  join: 'M3 12h12m-5-5 5 5-5 5M15 3h6v18h-6',
  projects: 'M3 7V4h7l2 3h9v13H3zM3 10h18',
  date: 'M4 5h16v16H4zM8 3v4m8-4v4M4 10h16M8 14h1m3 0h1m-5 3h1',
  done: 'M21 12a9 9 0 1 1-9-9 9 9 0 0 1 9 9M8 12l3 3 5-6',
  clock: 'M21 12a9 9 0 1 1-9-9 9 9 0 0 1 9 9M12 7v5l3 2',
  blocked: 'M21 12a9 9 0 1 1-9-9 9 9 0 0 1 9 9M8 12h8',
  warn: 'M12 3l10 17H2zM12 10v4m0 3v.2',
  bank: 'M2 9l10-6 10 6H2zM4 17h16m-18 4h20M6 10v7m6-7v7m6-7v7',
  wallet: 'M19 6V3L5 6q-2 .4-2 2v10q0 2 2 2h16V7H4m17 4h-6v5h6m-3-2.5h.1',
  truck:
    'M2 17V5h12v12H8M3 17h1m10-8h4l4 5v3h-2m-6 0h2M4 17a2 2 0 1 0 4 0 2 2 0 0 0-4 0m12 0a2 2 0 1 0 4 0 2 2 0 0 0-4 0',
  labels: 'M3 3h8l10 10-8 8L3 11zM7 7h.1',
  sort: 'M8 8l4-4 4 4m0 8-4 4-4-4',
  drag: 'M8 5h.1M8 12h.1M8 19h.1M16 5h.1M16 12h.1M16 19h.1',
  checklist: 'M3 6l2 2 4-5M3 16l2 2 4-5M12 6h9m-9 10h9',
  flag: 'M5 21V4c5-4 9 4 15 0v10c-6 4-10-4-15 0',
  close: 'M6 6l12 12M6 18 18 6',
  question: 'M21 12a9 9 0 1 1-9-9 9 9 0 0 1 9 9M9.5 9a2.5 2.5 0 1 1 4 2l-1.5 1v1.5m0 3v.1',
  tasks: 'M3 4h18v16H3zM7 9h.1M11 9h6M7 15h.1M11 15h6',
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
function glyph(key) {
  return `<svg class="glyph glyph-${key}" viewBox="0 0 24 24" aria-hidden="true"><path d="${workIcons[key] || workIcons.grid}"/></svg>`;
}
const shellBrand = `<span class="brand"><img alt="" src="/icon/${app}">${esc(workspaceName)}</span>`;
const shortcut = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘ K' : 'Ctrl K';
$('nav').innerHTML = `
 <button id="sections" aria-expanded="false" aria-controls="workspace" aria-label="Navigation">${glyph('menu')}</button>${shellBrand}
 <button id="quick" aria-label="Search this workspace" aria-keyshortcuts="Control+K Meta+K" disabled>${glyph('search')}<span>Jump to a page or record…</span><kbd>${shortcut}</kbd></button>
 <span class="grow"></span><small id="saveState"></small>
 <button id="connect" disabled>${glyph('connect')}Connect AI</button>
 <a href="/account" aria-label="Account" title="Account" id="profile">${glyph('user')}</a>`;
document.querySelector('main').insertAdjacentHTML(
  'beforebegin',
  `
 <aside id="workspace" aria-label="Workspace">
   <div class="identity">${shellBrand}<button id="hideRail" aria-label="Close navigation">${glyph('close')}</button></div>
   <div id="pages" role="navigation" aria-label="Pages"></div>
   <div id="projectPicker"></div>
   <div id="members"></div>
   <div id="asideFoot"><a href="/account" id="mobileAccount">${glyph('user')}Account</a><button id="help">${glyph('question')}Quick guide</button><a href="/">${glyph('grid')}All Toolsite apps</a></div>
 </aside><div hidden id="curtain"></div>
 <dialog id="command" aria-label="Search this workspace">
  <div class="quickhead">${glyph('search')}<input type="text" id="needle" autocomplete="off" role="combobox" aria-label="Search pages, actions and records" aria-controls="hits" aria-expanded="true" placeholder="Search pages, actions and records"><button aria-label="Close search" id="closeSearch">${glyph('close')}</button></div>
  <div role="listbox" aria-label="Search results" id="hits"></div>
  <div class="quickfoot"><span><kbd>↑</kbd><kbd>↓</kbd> Navigate</span><span><kbd>Enter</kbd> Open</span><span><kbd>Esc</kbd> Close</span></div>
 </dialog>`,
);
function toggleSections(open) {
  const rail = $('workspace');
  $('sections').setAttribute('aria-expanded', String(open));
  rail.classList.toggle('expanded', open);
  $('curtain').hidden = !open;
  document.querySelector('main').inert = open;
  $('nav').inert = open;
  if (open) rail.querySelector('[aria-current]')?.focus();
}
$('sections').onclick = () => toggleSections(true);
$('hideRail').onclick = $('curtain').onclick = () => {
  toggleSections(false);
  $('sections').focus();
};
$('pages').onclick = () => toggleSections(false);
matchMedia('(max-width:960px)').addEventListener('change', () => toggleSections(false));
let destinations = [],
  findRecords = () => [],
  quickActions = () => [];
function workspaceNav(items, current) {
  const icons = {
    invoices: 'invoice',
    customers: 'people',
    profit: 'chart',
    trial: 'list',
    workload: 'people',
    events: 'history',
    stock: 'box',
    reconcile: 'bank',
  };
  const groups = {
    ledger: { invoices: 'Sales', journal: 'Accounting', trial: 'Reports' },
    stockroom: { stock: 'Inventory', scan: 'Warehouse', events: 'Records' },
    planner: { projects: 'Planning' },
  };
  destinations = items.map(([key, label, icon]) => ({
    key,
    label,
    icon: icons[key] || (Object.hasOwn(workIcons, key) ? key : icon),
    run: () => {
      location.hash = key;
    },
  }));
  $('pages').innerHTML = destinations
    .map(({ key, label, icon }) => {
      if (key === current) document.title = label + ' · ' + workspaceName;
      const group = groups[app][key];
      return `${group ? '<div class="sectionTitle">' + group + '</div>' : ''}<a href="#${esc(key)}" ${key === current ? 'aria-current="page"' : ''}>${glyph(icon)}${esc(label)}</a>`;
    })
    .join('');
  const user = state.people.find((p) => p.id === state.me);
  if (user) {
    $('profile').textContent = user.name.slice(0, 2).toUpperCase();
    $('profile').title = user.name + ' · Account';
  }
  $('quick').disabled = $('connect').disabled = false;
  if (app !== 'planner') workspaceMembers();
}
function findField(id, label, value = '') {
  return `<label class="findField">${glyph('search')}<input id="${id}" type="search" aria-label="${label}" placeholder="${label}" value="${esc(value)}"></label>`;
}
const command = $('command'),
  needle = $('needle');
function openSearch() {
  if (!state?.doc || busy || interacting || dlg.open) return;
  toggleSections(false);
  if (app === 'stockroom') stopCamera();
  const actions = [
    ...quickActions(),
    { label: 'Connect AI', icon: 'connect', run: () => $('connect').click() },
    { label: 'Quick guide', icon: 'question', run: guide },
  ];
  const choices = [
    ['Actions', actions],
    ['Pages', destinations],
    ['Records', findRecords()],
  ];
  let shown = [],
    index = 0;
  function select(n) {
    if (!shown.length) {
      needle.removeAttribute('aria-activedescendant');
      return;
    }
    index = (n + shown.length) % shown.length;
    for (const row of $('hits').querySelectorAll('[role=option]'))
      row.setAttribute('aria-selected', String(+row.dataset.hit === index));
    needle.setAttribute('aria-activedescendant', 'hit' + index);
    $('hit' + index).scrollIntoView({ block: 'nearest' });
  }
  function update() {
    shown = [];
    const words = needle.value.toLowerCase().trim().split(/\s+/);
    $('hits').innerHTML =
      choices
        .map(([title, items]) => {
          const hits = items
            .filter(({ label, note = '', keywords = '' }) =>
              words.every((w) => (label + ' ' + note + ' ' + keywords).toLowerCase().includes(w)),
            )
            .slice(0, 40);
          return hits.length
            ? '<div class="sectionTitle">' +
                title +
                '</div>' +
                hits
                  .map((item) => {
                    const key = shown.push(item) - 1;
                    return `<div id="hit${key}" role="option" data-hit="${key}">${glyph(item.icon)}<div>${esc(item.label)}${item.note ? '<small>' + esc(item.note) + '</small>' : ''}</div>${glyph('arrow')}</div>`;
                  })
                  .join('')
            : '';
        })
        .join('') || '<div class="empty">No matching pages or records</div>';
    select(0);
    $('hits').scrollTop = 0;
  }
  function pick(i) {
    if (!shown[i]) return;
    command.close();
    shown[i].run();
  }
  needle.value = '';
  command.showModal();
  needle.focus();
  update();
  needle.oninput = update;
  needle.onkeydown = (e) => {
    if (e.isComposing) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      select(index + (e.key === 'ArrowDown' ? 1 : -1));
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      pick(index);
    }
  };
  $('hits').onclick = (e) => {
    const hit = e.target.closest('[data-hit]');
    if (hit) pick(+hit.dataset.hit);
  };
}
$('quick').onclick = openSearch;
$('closeSearch').onclick = () => command.close();
command.onclose = () => {
  needle.oninput = needle.onkeydown = $('hits').onclick = null;
  resume();
};
document.addEventListener('keydown', (e) => {
  if (dlg.open || command.open || e.isComposing) return;
  if (e.key === 'Escape' && $('workspace').classList.contains('expanded')) $('hideRail').click();
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    openSearch();
  } else if (
    e.key === '/' &&
    !e.altKey &&
    !e.metaKey &&
    !e.ctrlKey &&
    !e.target.matches('input,textarea,select,[contenteditable]')
  ) {
    e.preventDefault();
    const input = document.querySelector('.filters input[type=search]');
    toggleSections(false);
    if (input) input.select();
    else openSearch();
  }
});
function guide() {
  toggleSections(false);
  const text = {
    ledger: [
      [
        'invoice',
        'Issue an invoice',
        'Enter a customer and line items. Open the invoice number to print a copy or apply a partial payment.',
      ],
      [
        'bank',
        'Close a statement',
        'In Reconcile, enter the ending cash balance and check each matching entry. The difference must reach zero.',
      ],
    ],
    planner: [
      [
        'board',
        'Plan your board',
        'Choose a card to edit its owner, dates and dependencies. Drag a grip to move a card. With a card focused, use Shift and the left or right arrow to change columns.',
      ],
      [
        'gantt',
        'Adjust your schedule',
        'Drag a bar in Gantt to shift a task. Pull either edge to change its length.',
      ],
    ],
    stockroom: [
      [
        'scan',
        'Find stock',
        'Look up a SKU in Scan barcode with your camera, USB reader or keyboard. Print QR codes in Shelf labels.',
      ],
      [
        'orders',
        'Reorder low stock',
        'Review the suggested quantities. Record an order, then use Purchasing to receive full or partial deliveries.',
      ],
    ],
  };
  modal(
    workspaceName + ' quick guide',
    [
      ...text[app],
      [
        'people',
        'Work together',
        'Invite someone from the workspace menu. Only use sample data in this demo.',
      ],
      [
        'search',
        'Keyboard shortcuts',
        'Use ' + shortcut + ' to jump to actions, pages and records. Press / to focus the page search.',
      ],
    ]
      .map(
        ([icon, title, description]) =>
          `<div class="guideTip">${glyph(icon)}<div><h3>${title}</h3><p>${description}</p></div></div>`,
      )
      .join(''),
    'Done',
    () => {},
  );
}
$('help').onclick = guide;

$('connect').onclick = () => {
  const endpoint = location.origin + '/p/' + app + '/mcp';
  const example = {
    ledger: 'List overdue invoices, with remaining balances and days late for each client.',
    planner: 'Which tasks are blocked? List their dependencies and who can unblock them.',
    stockroom: 'What needs reordering? Include units already on order and the estimated cost.',
  };
  const prompt = 'Use ' + workspaceName + ' board ' + state.board + '. ' + example[app];
  modal(
    'Connect AI',
    `<p>Add the MCP URL to your assistant and sign in with your demo account. This connection has read-only access to workspaces you belong to.</p>
      <label>MCP URL<input aria-label="MCP URL" readonly value="${esc(endpoint)}"></label>
      <div class="example"><div class="row"><h3>Try this prompt</h3><button id="copyPrompt" type="button">Copy prompt</button></div><p>${esc(prompt)}</p></div>`,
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
  $('copyPrompt').onclick = async () => {
    try {
      await navigator.clipboard.writeText(prompt);
      $('copyPrompt').textContent = 'Copied';
    } catch {
      $('warn').textContent = 'Select the prompt text and copy it manually.';
    }
  };
};
function modal(title, body, confirm, submit, extra = '') {
  toggleSections(false);
  dlg.setAttribute('aria-label', title);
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
      $('warn').scrollIntoView({ block: 'nearest' });
    } finally {
      if (button) button.disabled = false;
    }
  };
  if (!dlg.open) dlg.showModal();
  dlg.scrollTop = 0;
  if (matchMedia('(pointer:fine)').matches)
    form
      .querySelector('input:not([readonly]):not([type=checkbox]):not([type=hidden]),textarea')
      ?.focus({ preventScroll: true });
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
    $('saveState').classList.remove('offline');
    $('saveState').textContent = watch?.readyState === WebSocket.OPEN ? 'Live' : 'Saved';
  } catch (e) {
    $('saveState').classList.add('offline');
    $('saveState').textContent = 'Not saved';
    if (e.status === 409) refreshSoon = true;
    throw e;
  } finally {
    busy = false;
    resume();
  }
}
function resume() {
  if (!busy && !command.open && !dlg.open && !interacting && refreshSoon) {
    refreshSoon = false;
    sync();
  }
}
dlg.onclose = resume;
async function sync() {
  if (busy || command.open || dlg.open || interacting) {
    refreshSoon = true;
    return;
  }
  const old = state;
  try {
    const next = await api('state?board=' + old.board);
    if (state !== old || next.rev < state.rev) return;
    if (busy || command.open || dlg.open || interacting) {
      refreshSoon = true;
      return;
    }
    if (next.rev !== state.rev || next.people.length !== state.people.length) {
      const field = document.activeElement;
      const searchID = field.matches('.filters input[type=search]') && field.id;
      const caret = searchID ? field.selectionStart : 0;
      state = next;
      render();
      if (searchID && $(searchID)) {
        $(searchID).focus({ preventScroll: true });
        $(searchID).setSelectionRange(caret, caret);
      }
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
  watch.onopen = () => {
    $('saveState').classList.remove('offline');
    $('saveState').textContent = 'Live';
  };
  watch.onclose = () => {
    $('saveState').classList.add('offline');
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
    '<div class="sectionTitle eyebrow">' +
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
    '<button id="share">' +
    glyph('people') +
    'Members (' +
    state.people.length +
    ')</button><button id="joinSpace">' +
    glyph('join') +
    'Join workspace</button>';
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

// Render the same metric grammar on each page without assuming a metric is actionable.
function metrics(items) {
  $('stats').innerHTML = items
    .map(
      ([icon, label, value, alert]) =>
        `<div class="${alert ? 'attention' : ''}"><span>${glyph(icon)}${esc(label)}</span><strong>${esc(value)}</strong></div>`,
    )
    .join('');
}

// Sort the underlying records before rendering and exporting. Never parse
// formatted currency, dates or localized quantities back out of a table.
const sortingByPage = new Map();
function orderRows(page, rows, getters) {
  const sort = sortingByPage.get(page);
  if (!sort) return rows;
  const read = getters[sort.index];
  if (!read) return rows;
  const names = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
  return rows.sort((a, b) => {
    const x = read(a),
      y = read(b);
    return sort.direction * (typeof x === 'number' ? x - y : names.compare(x, y));
  });
}
function orderHead(page, container, getters, redraw) {
  const sort = sortingByPage.get(page);
  container.querySelectorAll('thead th').forEach((cell, index) => {
    if (!getters[index]) return;
    const active = sort?.index === index;
    const direction = active ? sort.direction : 0;
    if (active) cell.setAttribute('aria-sort', direction === 1 ? 'ascending' : 'descending');
    cell.innerHTML = `<button data-sort="${index}">${esc(cell.textContent)}${glyph(active ? 'down' : 'sort')}</button>`;
    cell.firstElementChild.onclick = () => {
      sortingByPage.set(page, { index, direction: direction === 1 ? -1 : 1 });
      redraw();
      container.querySelector(`[data-sort="${index}"]`)?.focus({ preventScroll: true });
    };
  });
}
