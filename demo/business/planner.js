const lanes = ['Backlog', 'In progress', 'Review', 'Done'],
  colors = ['#8294a6', '#577fe2', '#d7952a', '#219878'],
  priority = ['Low', 'Medium', 'High'];
const initialAnchor = () => day(matchMedia('(max-width:700px)').matches ? -2 : -6);
let view = 'board',
  person = '',
  anchor = initialAnchor(),
  drag;
const diff = (a, b) => Math.round((Date.parse(a) - Date.parse(b)) / 86400000);
function seed() {
  const doc = {
    name: 'Studio launch',
    rows: [
      ['Book launch photographer', 0, 1, 3, 6],
      ['Prepare first-week schedule', 0, 0, 6, 11],
      ['Order window signage', 0, 2, 2, 5],
      ['Build the booking page', 1, 2, -2, 3],
      ['Set up front desk', 1, 1, 0, 4],
      ['Confirm opening offers', 2, 1, -3, -1],
      ['Proof the welcome pack', 2, 0, -1, 2],
      ['Choose the color palette', 3, 1, -5, -3],
      ['Reserve the venue', 3, 2, -6, -5],
    ].map(([title, lane, priority, s, e], i) => ({
      id: id(),
      title,
      lane,
      priority,
      date: day(s),
      end: day(e),
      owner: [3, 5, 7].includes(i) ? state.me : null,
      note:
        [
          'Confirm rights to use photos on our booking page.',
          'Assign front desk coverage for all classes.',
          'Get a proof before cutting vinyl.',
          'Include confirmation emails and a cancellation link.',
          'Check in a test booking from the tablet.',
          'Approve the first-month discount.',
          'Check dates against the booking page.',
        ][i] || '',
      hours: [3, 5, 2, 14, 6, 1, 3, 2, 1][i],
    })),
  };
  const rows = doc.rows;
  rows[1].depends = [rows[3].id, rows[4].id];
  rows[2].depends = [rows[7].id];
  rows[3].checks = [
    [true, 'Set up class types'],
    [false, 'Test mobile checkout'],
    [false, 'Verify confirmation email'],
  ];
  rows[4].checks = [
    [true, 'Mount tablet'],
    [false, 'Connect receipt printer'],
  ];
  rows[6].depends = [rows[5].id];
  return doc;
}
function who(n) {
  const person = state.people.find((p) => p.id === n);
  if (!person) return 'Unassigned';
  return person.name === 'Member' || state.people.some((p) => p !== person && p.name === person.name)
    ? person.name + ' #' + person.id
    : person.name;
}
const options = (list, value) =>
  list
    .map(
      ([key, label]) =>
        '<option value="' +
        esc(key) +
        '" ' +
        (String(key) === String(value) ? 'selected' : '') +
        '>' +
        esc(label) +
        '</option>',
    )
    .join('');
const people = () =>
  state.people.map((p) => [p.id, p.name + (p.id === state.me ? ' (you)' : '') + ' · #' + p.id]);
const byId = (key) => state.doc.rows.find((t) => t.id === key);
// Projects in a workspace share its members. Original tasks belong to its first project.
let project = 'main',
  filter = '',
  search = '',
  currentBoard;
const projects = () => [
  { id: 'main', name: state.doc.name, order: state.doc.order },
  ...(state.doc.projects || []),
];
const projectInfo = () => projects().find((p) => p.id === project);
const tasks = () => state.doc.rows.filter((t) => (t.project || 'main') === project);
const pending = (t) => t.lane !== 3;
const late = (t) => pending(t) && t.end < day(0);
const upcoming = (t) => pending(t) && t.end >= day(0) && t.end <= day(6);
const predecessors = (t) => (t.depends || []).map(byId).filter(Boolean);
const blockers = (t) => predecessors(t).filter(pending);
const blocked = (t) => pending(t) && blockers(t).length > 0;
const filters = {
  '': ['All tasks', () => true],
  open: ['Open', pending],
  mine: ['My open tasks', (t) => pending(t) && t.owner === state.me],
  late: ['Overdue', late],
  due: ['Due in 7 days', upcoming],
  blocked: ['Blocked', blocked],
  high: ['High priority', (t) => pending(t) && t.priority === 2],
};
function resetFilters() {
  filter = person = search = '';
}
function changeProject(key) {
  project = key;
  resetFilters();
  anchor = initialAnchor();
}
function projectDoc(changes) {
  if (project === 'main') return { ...state.doc, ...changes };
  return {
    ...state.doc,
    projects: state.doc.projects.map((p) => (p.id === project ? { ...p, ...changes } : p)),
  };
}
function editProject(create) {
  modal(
    create ? 'New project' : 'Rename project',
    fields([
      'Project name',
      '<input name="name" maxlength="60" required value="' +
        esc(create ? '' : projectInfo().name) +
        '">',
    ]) + '<p>Everyone in this workspace can see and edit all of its projects.</p>',
    create ? 'Create project' : 'Save',
    async (f) => {
      const name = f.name.trim();
      if (
        !name ||
        projects().some(
          (p) => (create || p.id !== project) && p.name.toLowerCase() === name.toLowerCase(),
        )
      )
        throw Error('Choose a unique project name.');
      if (!create) return save(projectDoc({ name }));
      if (projects().length >= 24) throw Error('This workspace already has 24 projects.');
      const key = id();
      await save({ ...state.doc, projects: [...(state.doc.projects || []), { id: key, name }] });
      changeProject(key);
      history.pushState(null, '', '#board');
      render();
    },
  );
}
function summary(all) {
  const done = all.filter((t) => !pending(t)).length;
  return (
    '<div class="summary"><div><span>' +
    glyph('done') +
    'Completed</span><strong>' +
    done +
    ' / ' +
    all.length +
    '</strong><progress max="' +
    (all.length || 1) +
    '" value="' +
    done +
    '" aria-label="Completed tasks"></progress></div>' +
    ['late', 'due', 'blocked']
      .map((k) => {
        const count = all.filter(filters[k][1]).length;
        return (
          '<button data-filter="' +
          k +
          '" aria-pressed="' +
          (filter === k) +
          '"><span>' +
          glyph({ late: 'clock', due: 'date', blocked: 'blocked' }[k]) +
          filters[k][0] +
          '</span><strong class="' +
          (count && k === 'late' ? 'bad' : '') +
          '">' +
          count +
          '</strong></button>'
        );
      })
      .join('') +
    '</div>'
  );
}
const pages = [
  ['projects', 'Projects', 'folder'],
  ['board', 'Kanban', 'board'],
  ['gantt', 'Gantt', 'calendar'],
  ['tasks', 'Tasks', 'list'],
  ['workload', 'Workload', 'users'],
];
// Sidebar links retain workspace and project when copied, reloaded or revisited.
const route = () => new URLSearchParams(location.search);
function restorePage() {
  resetFilters();
  const board = Number(route().get('workspace'));
  if (!state || state.board !== board) {
    start(board).then(() => {
      if (board && !state) start();
    });
  } else if (state.doc) {
    changeProject(route().get('project') || 'main');
    render();
  }
}
addEventListener('popstate', restorePage);
function render() {
  if (state.board !== currentBoard || !projectInfo()) {
    currentBoard = state.board;
    const url = route();
    const linked =
      Number(url.get('workspace')) === state.board &&
      projects().find((p) => p.id === url.get('project'));
    changeProject(linked ? linked.id : 'main');
  }
  const url = new URL(location.href);
  url.searchParams.set('workspace', state.board);
  url.searchParams.set('project', project);
  if (url.href !== location.href) history.replaceState(null, '', url);
  view = pages.find(([k]) => '#' + k === location.hash)?.[0] || 'board';
  workspaceNav(pages, view);
  const all = tasks(),
    needle = search.trim().toLowerCase();
  const list = all.filter(
    (t) =>
      (!person || String(t.owner ?? 'none') === person) &&
      filters[filter][1](t) &&
      (!needle ||
        [t.title, t.note, who(t.owner), ...(t.checks || []).map((c) => c[1])]
          .join(' ')
          .toLowerCase()
          .includes(needle)),
  );
  const prior = document.querySelector('.board,.timeline'),
    offset = prior?.scrollLeft || 0,
    top = prior?.scrollTop || 0;
  $('projectPicker').innerHTML = `<div class="sectionTitle">Current project</div>
 <select aria-label="Switch project" id="projects">${options(
   projects().map((p) => [p.id, p.name]),
   project,
 )}</select>
 <button id="newProject">${glyph('add')}New project</button>`;
  $('members').innerHTML = `<div class="sectionTitle">Workspace</div>
 <select aria-label="Switch workspace" id="boards">${options(
   state.boards.map((b) => [b.id, b.mine ? 'My workspace' : b.name + ' · #' + b.id]),
   state.board,
 )}</select>
 <button id="team">${glyph('people')}Team (${state.people.length})</button>`;
  $('screen').innerHTML = '';
  $('projects').onchange = (e) => {
    changeProject(e.target.value);
    toggleSections(false);
    if (view === 'projects') history.pushState(null, '', '#board');
    render();
  };
  $('boards').onchange = (e) => {
    toggleSections(false);
    start(+e.target.value);
  };
  $('newProject').onclick = () => editProject(true);
  $('team').onclick = team;
  if (view === 'projects') {
    $('screen').insertAdjacentHTML('beforeend', portfolio());
    $('createProject').onclick = () => editProject(true);
    document.querySelectorAll('[data-project]').forEach(
      (el) =>
        (el.onclick = () => {
          changeProject(el.dataset.project);
          history.pushState(null, '', '#board');
          render();
        }),
    );
    return;
  }
  $('screen').insertAdjacentHTML(
    'beforeend',
    `<div class="toolbar title-row"><div class="actions"><h1>${esc(projectInfo().name)}</h1><button id="rename" aria-label="Rename project" title="Rename project">${glyph('edit')}</button></div>
 <div class="actions"><button id="export" aria-label="Export CSV" title="Export CSV">${glyph('download')}<span>Export CSV</span></button><button class="primary" id="add">+ New task</button></div></div>
 ${summary(all)}
 <div class="filters">
 ${findField('find', 'Search tasks or notes', search)}
 <select aria-label="Task filter" id="filter">${options(
   Object.entries(filters).map(([k, v]) => [k, v[0]]),
   filter,
 )}</select>
 <select aria-label="Assignee" id="person">${options([['', 'All assignees'], ['none', 'Unassigned'], ...people()], person)}</select>
 ${filter || person || search ? '<button id="clear">Clear filters</button>' : ''}
 <span class="grow"></span><small role="status">${list.length} of ${all.length} tasks</small></div>
 ${view === 'gantt' ? '<div class="actions scope"><button id="prev" aria-label="Previous week">←</button><button id="today">Today</button><button id="next" aria-label="Next week">→</button><small>Drag bars to move dates or pull either end to resize.</small></div>' : ''}
 ${{ board: kanban, gantt: timeline, workload, tasks: taskList }[view](list)}
 ${!list.length ? '<p class="empty">' + (all.length ? 'No matching tasks. Clear filters to see the project.' : 'Add your first task with + New task.') + '</p>' : ''}`,
  );
  $('rename').onclick = () => editProject(false);
  $('export').disabled = !list.length;
  $('export').onclick = () =>
    download('project-tasks', [
      [
        'Project',
        'Task',
        'Status',
        'Assignee',
        'Priority',
        'Start',
        'Due',
        'Estimated hours',
        'Predecessors',
        'Blocked by',
        'Checklist',
        'Notes',
      ],
      ...list.map((t) => [
        projectInfo().name,
        t.title,
        lanes[t.lane],
        who(t.owner),
        priority[t.priority],
        t.date,
        t.end,
        t.hours || '',
        predecessors(t)
          .map((p) => p.title)
          .join(', '),
        blockers(t)
          .map((p) => p.title)
          .join(', '),
        (t.checks || []).map(([done, label]) => (done ? '[x] ' : '[ ] ') + label).join('\n'),
        t.note,
      ]),
    ]);
  $('find').oninput = (e) => {
    search = e.target.value;
    const position = e.target.selectionStart;
    render();
    $('find').focus({ preventScroll: true });
    $('find').setSelectionRange(position, position);
  };
  $('person').onchange = (e) => {
    person = e.target.value;
    render();
  };
  $('filter').onchange = (e) => {
    filter = e.target.value;
    render();
  };
  if ($('clear'))
    $('clear').onclick = () => {
      resetFilters();
      render();
    };
  document.querySelectorAll('[data-filter]').forEach(
    (el) =>
      (el.onclick = () => {
        const next = el.dataset.filter === filter ? '' : el.dataset.filter;
        resetFilters();
        filter = next;
        render();
      }),
  );
  $('add').onclick = () => edit();
  if (view === 'workload' || view === 'tasks') {
    document
      .querySelectorAll('[data-id]')
      .forEach((el) => (el.onclick = () => edit(byId(el.dataset.id))));
    if ($('sort'))
      $('sort').onchange = (e) => {
        sort = e.target.value;
        render();
      };
    return;
  }
  const area = document.querySelector('.board,.timeline');
  area.scrollLeft = offset;
  area.scrollTop = top;
  document
    .querySelectorAll('[data-add]')
    .forEach((el) => (el.onclick = () => edit(null, +el.dataset.add)));
  if (view === 'gantt')
    for (const [k, n] of [
      ['prev', -7],
      ['today', 0],
      ['next', 7],
    ])
      $(k).onclick = () => {
        anchor = n ? plus(anchor, n) : initialAnchor();
        render();
        document.querySelector('.timeline').scrollLeft = 0;
      };
  document.querySelectorAll('[data-jump]').forEach(
    (btn) =>
      (btn.onclick = () => {
        const dest = area.querySelector('[data-lane="' + btn.dataset.jump + '"]');
        area.scrollLeft += dest.getBoundingClientRect().left - area.getBoundingClientRect().left;
      }),
  );
  area.onpointerdown = down;
  area.onclick = (e) => {
    if (Date.now() < (down.until || 0)) return;
    const key = e.target.closest('[data-id]')?.dataset.id;
    if (key) edit(byId(key));
  };
  area.onkeydown = async (e) => {
    if (e.target.matches('.card') && e.shiftKey && ['ArrowLeft', 'ArrowRight'].includes(e.key)) {
      e.preventDefault();
      if (busy || drag || e.repeat) return;
      const row = byId(e.target.dataset.id),
        lane = order()[order().indexOf(row.lane) + (e.key === 'ArrowRight' ? 1 : -1)];
      if (lane === undefined) return;
      try {
        await save({ ...state.doc, rows: state.doc.rows.map((r) => (r === row ? { ...r, lane } : r)) });
        const card = [...document.querySelectorAll('.board .card')].find(
          (el) => el.dataset.id === row.id,
        );
        (card || document.querySelector('[data-lane="' + lane + '"] header'))?.focus();
        notice(row.title + ' moved to ' + lanes[lane] + '.');
      } catch (err) {
        notice(err.message, true);
      }
      return;
    }
    if (e.target.matches('.lane header') && ['ArrowRight', 'ArrowLeft'].includes(e.key)) {
      e.preventDefault();
      const from = +e.target.parentElement.dataset.lane;
      const to = order()[order().indexOf(from) + (e.key === 'ArrowRight' ? 1 : -1)];
      if (to !== undefined)
        moveLane(from, to).then(() =>
          document.querySelector('[data-lane="' + from + '"] header')?.focus(),
        );
    }
    if ((e.key === 'Enter' || e.key === ' ') && e.target.classList.contains('card')) {
      e.preventDefault();
      edit(byId(e.target.dataset.id));
    }
  };
}
function portfolio() {
  return (
    '<div class="toolbar"><h1>Projects</h1><button id="createProject" class="primary">+ New project</button></div><div class="portfolio">' +
    projects()
      .map((p) => {
        const all = state.doc.rows.filter((t) => (t.project || 'main') === p.id);
        const due = all.filter(pending).sort(byDue)[0];
        return `<button data-project="${esc(p.id)}"><strong>${esc(p.name)}</strong>
 <progress aria-label="Completed" value="${all.filter((t) => !pending(t)).length}" max="${all.length || 1}"></progress>
 <span>${all.filter(pending).length} open · ${all.filter(late).length} overdue · ${all.filter(blocked).length} blocked</span>
 <small>${due ? short(due.end) + ' · ' + esc(due.title) : 'No open tasks'}</small></button>`;
      })
      .join('') +
    '</div>'
  );
}
const byDue = (a, b) => a.end.localeCompare(b.end) || b.priority - a.priority;
function details(t) {
  const labels = [];
  if (blocked(t))
    labels.push(
      '<span class="tag warn" title="' +
        esc(
          blockers(t)
            .map((p) => p.title)
            .join(', '),
        ) +
        '">Blocked</span>',
    );
  if (t.hours) labels.push('<span>' + glyph('clock') + t.hours + 'h</span>');
  if (t.checks?.length)
    labels.push(
      '<span>' +
        glyph('checklist') +
        t.checks.filter((c) => c[0]).length +
        '/' +
        t.checks.length +
        '</span>',
    );
  return labels.length ? '<small class="bits">' + labels.join('') + '</small>' : '';
}
function workload(list) {
  const groups = [...state.people, { id: null, name: 'Unassigned' }]
    .map((p) => {
      const assigned = list.filter((t) => t.owner === p.id && pending(t)).sort(byDue);
      const hours = assigned.reduce((n, t) => n + (t.hours || 0), 0);
      return { p, assigned, hours };
    })
    .filter((g) => !person || person === String(g.p.id ?? 'none'));
  const max = Math.max(1, ...groups.map((g) => g.hours));
  return (
    '<div class="scope"><h2>Open work by assignee</h2><p>Bars compare total estimated hours. Select a task to reassign it.</p></div><div class="loads">' +
    groups
      .map(
        ({ p, assigned, hours }) => `
 <section class="panel pad"><div class="row"><h2>${esc(p.name)}${p.id ? ' · #' + p.id : ''}</h2><strong>${hours}h</strong></div>
 <progress max="${max}" value="${hours}" aria-label="Estimated hours"></progress>
 <p>${assigned.length} open · ${assigned.filter(late).length} overdue · ${assigned.filter((t) => !t.hours).length} unestimated</p>
 ${assigned.map((t) => `<button data-id="${esc(t.id)}"><span>${esc(t.title)}${details(t)}</span><time class="${late(t) ? 'bad' : ''}">${short(t.end)}</time></button>`).join('')}
 </section>`,
      )
      .join('') +
    '</div>'
  );
}
let sort = 'due';
function taskList(list) {
  const sorting = {
    due: byDue,
    priority: (a, b) => b.priority - a.priority || byDue(a, b),
    status: (a, b) => a.lane - b.lane || byDue(a, b),
    start: (a, b) => a.date.localeCompare(b.date),
  };
  return (
    '<div class="row scope"><h2>Task register</h2><select id="sort" aria-label="Sort tasks">' +
    options(
      [
        ['due', 'Due date'],
        ['priority', 'Priority'],
        ['status', 'Status'],
        ['start', 'Start date'],
      ],
      sort,
    ) +
    '</select></div><div class="panel register">' +
    list
      .sort(sorting[sort])
      .map(
        (t) => `<button data-id="${esc(t.id)}"><span><strong>${esc(t.title)}</strong>${details(t)}
 ${
   blocked(t)
     ? '<small>Waiting for ' +
       esc(
         blockers(t)
           .map((p) => p.title)
           .join(', '),
       ) +
       '</small>'
     : ''
 }</span>
 <span>${esc(who(t.owner))}</span><span class="stage" style="--color:${colors[t.lane]}">${lanes[t.lane]}</span><span class="priority p${t.priority}">${glyph('flag')}${priority[t.priority]}</span>
 <time class="${late(t) ? 'bad' : ''}">Due ${short(t.end)}</time></button>`,
      )
      .join('') +
    '</div>'
  );
}
const order = () => projectInfo().order || [0, 1, 2, 3];
async function moveLane(from, to) {
  const next = [...order()];
  const target = next.indexOf(to);
  next.splice(next.indexOf(from), 1);
  next.splice(target, 0, from);
  try {
    if (from !== to) await save(projectDoc({ order: next }));
    else render();
  } catch (e) {
    render();
    notice(e.message, true);
  }
  resume();
}
function kanban(tasks) {
  return (
    '<div class="laneJump" aria-label="Jump to column">' +
    order()
      .map((i) => `<button data-jump="${i}">${lanes[i]}</button>`)
      .join('') +
    '</div><div class="board">' +
    order()
      .map((i) => {
        const label = lanes[i];
        const list = tasks.filter((t) => t.lane === i);
        return (
          '<section class="lane" data-lane="' +
          i +
          '" style="--color:' +
          colors[i] +
          '"><header tabindex="0" title="Drag or use the left and right arrow keys to reorder"><i></i>' +
          label +
          ' <small>' +
          list.length +
          '</small><button aria-label="Add to ' +
          label +
          '" data-add="' +
          i +
          '">+</button></header>' +
          list
            .map(
              (
                t,
              ) => `<article class="card" data-id="${esc(t.id)}" aria-keyshortcuts="Shift+ArrowLeft Shift+ArrowRight" role="button" tabindex="0">
 <div class="row"><span class="priority p${t.priority}">${glyph('flag')}${priority[t.priority]}</span><span class="handle">${glyph('drag')}</span></div>
 <h3>${esc(t.title)}</h3>
 ${details(t)}
 <div class="row"><span class="person" title="${esc(who(t.owner))}"><span class="avatar ${t.owner ? '' : 'nobody'}">${t.owner ? esc(who(t.owner)[0].toUpperCase()) : glyph('user')}</span>${esc(t.owner === state.me ? 'You' : who(t.owner))}</span>
 <time class="${late(t) ? 'bad' : ''}" datetime="${t.end}">${glyph('date')}${t.end === day(0) ? 'Today' : short(t.end)}</time></div>
 </article>`,
            )
            .join('') +
          '</section>'
        );
      })
      .join('') +
    '</div>'
  );
}
function timeline(tasks) {
  const days = 42;
  return (
    '<div class="panel timeline"><div class="dates"><div class="task">' +
    short(anchor) +
    ' · ' +
    anchor.slice(0, 4) +
    '</div>' +
    Array.from({ length: days }, (_, i) => {
      const d = plus(anchor, i),
        w = new Date(d + 'T12:00').getDay();
      return (
        '<time class="' +
        (d === day(0) ? 'today' : w === 0 || w === 6 ? 'off' : '') +
        '"><small>' +
        ['Su', 'Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa'][w] +
        '</small>' +
        (d.endsWith('-01') ? short(d) : d.slice(-2)) +
        '</time>'
      );
    }).join('') +
    '</div>' +
    tasks
      .map((t) => {
        const s = diff(t.date, anchor),
          e = diff(t.end, anchor),
          today = diff(day(0), anchor);
        return (
          '<div class="gantt-row" data-id="' +
          esc(t.id) +
          '"><button class="task"><i>' +
          glyph('drag') +
          '</i><span>' +
          esc(t.title) +
          '</span></button><div class="track" style="width:' +
          days * 38 +
          'px;overflow:hidden;--today:' +
          today * 38 +
          'px">' +
          '<div class="bar" title="' +
          esc(t.title + ' · ' + who(t.owner) + ' · ' + short(t.date) + ' to ' + short(t.end)) +
          '" style="--color:' +
          colors[t.lane] +
          ';left:' +
          s * 38 +
          'px;width:' +
          ((e - s + 1) * 38 - 2) +
          'px"><i data-edge="date">│</i><strong>' +
          esc(t.title) +
          '</strong><i data-edge="end">│</i></div></div></div>'
        );
      })
      .join('') +
    '</div>'
  );
}
function team() {
  const code = state.mine
    ? '<button type="button" id="invite">Create invite code</button><p id="code"></p>'
    : '';
  modal(
    'Workspace team',
    '<p>' +
      people()
        .map((p) => esc(p[1]))
        .join('<br>') +
      '</p>' +
      '<p>Members can see each other’s demo usernames and edit all projects in this workspace. Share only sample data.</p>' +
      code,
    'Done',
    async () => {},
    '<button type="button" id="join">Join another workspace</button>',
  );
  if (state.mine)
    $('invite').onclick = async () => {
      try {
        const v = await api('invite', { board: state.board });
        $('code').innerHTML =
          'Anyone with this code can join for one hour. A new code replaces the previous one.<input aria-label="Invite code" readonly value="' +
          esc(v.code) +
          '"><button type="button" id="copy">Copy code</button>';
        $('copy').onclick = async () => {
          try {
            await navigator.clipboard.writeText(v.code);
            $('copy').textContent = 'Copied';
          } catch {
            $('code').querySelector('input').select();
          }
        };
      } catch (e) {
        $('warn').textContent = e.message;
      }
    };
  $('join').onclick = () =>
    modal(
      'Join a workspace',
      '<p>Your demo username will be visible to workspace members. You can switch back to your board at any time.</p>' +
        fields(['Invite code', '<input name="code" required autocomplete="off">']),
      'Join workspace',
      async (f) => {
        const v = await api('join', { code: f.code.trim() });
        person = '';
        await start(v.board);
      },
    );
}
function checklistItem([checked, label]) {
  return `<div class="line"><input type="checkbox" aria-label="Finished" ${checked ? 'checked' : ''}>
 <input type="text" maxlength="100" aria-label="Checklist item" placeholder="Add a step" value="${esc(label)}">
 <button type="button" aria-label="Remove step">×</button></div>`;
}
function edit(t, lane = 0) {
  const row = t || {
    id: id(),
    project,
    title: '',
    lane,
    priority: 1,
    note: '',
    owner: person && person !== 'none' ? +person : null,
    date: day(0),
    end: day(2),
  };
  const others = tasks().filter((item) => item !== t);
  const successors = others.filter((item) => item.depends?.includes(row.id));
  const choices = others
    .map(
      (item) =>
        `<label><input type="checkbox" value="${esc(item.id)}" ${row.depends?.includes(item.id) ? 'checked' : ''}>${esc(item.title)} · ${lanes[item.lane]}</label>`,
    )
    .join('');
  modal(
    t ? 'Edit task' : 'New task',
    fields(['Task', '<input name="title" required maxlength="100" value="' + esc(row.title) + '">']) +
      '<div class="pair">' +
      fields(
        [
          'Assign to',
          '<select name="owner">' +
            options([['', 'Unassigned'], ...people()], row.owner ?? '') +
            '</select>',
        ],
        [
          'Estimated hours',
          '<input type="number" min="1" max="10000" name="hours" placeholder="Not estimated" value="' +
            esc(row.hours) +
            '">',
        ],
        [
          'Status',
          '<select name="lane">' +
            options(
              lanes.map((v, i) => [i, v]),
              row.lane,
            ) +
            '</select>',
        ],
        [
          'Priority',
          '<select name="priority">' +
            options(
              priority.map((v, i) => [i, v]),
              row.priority,
            ) +
            '</select>',
        ],
        ['Start', dateField(row.date)],
        ['Due', dateField(row.end).replace('name="date"', 'name="end"')],
      ) +
      '</div>' +
      fields(['Notes', '<textarea maxlength="500" name="note">' + esc(row.note) + '</textarea>']) +
      '<div><div class="row"><h3>Checklist</h3><button type="button" id="step">+ Step</button></div><div id="checks">' +
      (row.checks || []).map(checklistItem).join('') +
      '</div></div>' +
      (choices
        ? '<details id="deps"><summary>Depends on · ' +
          (row.depends?.length || 0) +
          '</summary><div>' +
          choices +
          '</div></details>'
        : '') +
      (successors.length
        ? '<p>Followed by ' + esc(successors.map((p) => p.title).join(', ')) + '</p>'
        : '') +
      '<p id="waiting"></p><button type="button" id="shift" hidden>Start after dependencies</button>',
    t ? 'Save task' : 'Add task',
    async (f) => {
      if (f.date > f.end) throw Error('Choose a due date on or after the start date.');
      if (!f.title.trim()) throw Error('Enter a task title.');
      const depends = selected();
      if (depends.length > 20) throw Error('Select at most 20 dependencies.');
      const visited = new Set();
      function cycle(key) {
        if (key === row.id) return true;
        if (visited.has(key)) return false;
        visited.add(key);
        return byId(key)?.depends?.some(cycle);
      }
      if (depends.some(cycle))
        throw Error('This would create a circular dependency. Choose different tasks.');
      const checks = [...$('checks').children]
        .map((el) => [el.children[0].checked, el.children[1].value.trim()])
        .filter((c) => c[1]);
      const updated = {
        ...row,
        ...f,
        depends,
        checks,
        title: f.title.trim(),
        hours: +f.hours || null,
        owner: +f.owner || null,
        lane: +f.lane,
        priority: +f.priority,
      };
      await save({
        ...state.doc,
        rows: t ? state.doc.rows.map((r) => (r === t ? updated : r)) : [...state.doc.rows, updated],
      });
      if (!t) {
        resetFilters();
        render();
      }
    },
    t ? '<button id="remove" type="button" class="bad">Delete</button>' : '',
  );
  const selected = () => [...form.querySelectorAll('#deps input:checked')].map((el) => el.value);
  const dates = form.elements;
  function updateDates() {
    const keys = selected();
    const waiting = keys.map(byId).filter(pending);
    $('deps').querySelector('summary').textContent = 'Depends on · ' + keys.length;
    $('waiting').textContent = waiting.length
      ? 'Waiting for ' + waiting.map((p) => p.title).join(', ')
      : '';
    const end = waiting
      .map((t) => t.end)
      .sort()
      .pop();
    $('shift').hidden = !(
      end &&
      dates.date.value &&
      dates.end.value &&
      dates.date.value <= end &&
      dates.date.value <= dates.end.value
    );
    $('shift').onclick = () => {
      const n = diff(end, dates.date.value) + 1;
      const next = plus(dates.end.value, n);
      if (next > '2100-12-31') {
        $('warn').textContent = 'This exceeds the date range.';
        return;
      }
      dates.end.value = next;
      dates.date.value = plus(end, 1);
      updateDates();
    };
  }
  if ($('deps')) {
    $('deps').onchange = dates.date.onchange = dates.end.onchange = updateDates;
    updateDates();
  }
  $('step').onclick = () => {
    if ($('checks').children.length >= 30) {
      $('warn').textContent = 'Use at most 30 checklist steps.';
      return;
    }
    $('checks').insertAdjacentHTML('beforeend', checklistItem([false, '']));
    $('checks').lastElementChild.children[1].focus();
  };
  $('checks').onclick = (e) => {
    if (e.target.matches('button')) e.target.parentNode.remove();
  };
  if (t)
    $('remove').onclick = async () => {
      if (
        confirm(
          successors.length
            ? 'Delete this task and remove it from dependent tasks?'
            : 'Delete this task?',
        )
      ) {
        try {
          await save({
            ...state.doc,
            rows: state.doc.rows
              .filter((r) => r !== t)
              .map((r) =>
                r.depends?.includes(t.id) ? { ...r, depends: r.depends.filter((k) => k !== t.id) } : r,
              ),
          });
          dlg.close();
        } catch (e) {
          $('warn').textContent = e.message;
        }
      }
    };
}
function down(e) {
  if (e.target.closest('button[data-add]')) return;
  const column = e.target.closest('.lane header')?.parentElement;
  const item = column || e.target.closest('[data-id]'),
    bar = e.target.closest('.bar');
  if (!item || e.button !== 0 || busy || drag) return;
  if (!bar && view === 'gantt' && !e.target.closest('i')) return;
  if (!column && !bar && e.pointerType === 'touch' && !e.target.closest('.handle,i')) return;
  interacting = true;
  drag = {
    item,
    bar,
    area: e.currentTarget,
    column,
    task: column ? null : byId(item.dataset.id),
    edge: e.target.dataset.edge,
    x: e.clientX,
    y: e.clientY,
    scroll: e.currentTarget.scrollLeft,
    pointer: e.pointerId,
  };
  item.setPointerCapture(e.pointerId);
}
window.addEventListener('pointermove', (e) => {
  const d = drag;
  if (!d || d.pointer !== e.pointerId) return;
  if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 5) return;
  d.moved = true;
  document.body.classList.add('dragging');
  const rect = d.area.getBoundingClientRect();
  if (e.clientX > rect.right - 32) d.area.scrollLeft += 16;
  if (e.clientX < rect.left + 32) d.area.scrollLeft -= 16;
  if (d.bar) {
    const n = Math.round((e.clientX - d.x + d.area.scrollLeft - d.scroll) / 38);
    let s = plus(d.task.date, d.edge === 'end' ? 0 : n),
      f = plus(d.task.end, d.edge === 'date' ? 0 : n);
    if (s > f) {
      if (d.edge === 'date') s = f;
      else f = s;
    }
    d.change = { date: s, end: f };
    d.bar.style.left = diff(s, anchor) * 38 + 'px';
    d.bar.style.width = (diff(f, s) + 1) * 38 - 2 + 'px';
    d.bar.querySelector('strong').textContent = short(s) + ' – ' + short(f);
    return;
  }
  if (!d.copy) {
    d.copy = document.createElement('div');
    d.copy.className = 'card drag-copy';
    d.copy.textContent = d.column ? lanes[+d.column.dataset.lane] : d.task.title;
    document.body.append(d.copy);
  }
  d.copy.style.left = e.clientX + 10 + 'px';
  d.copy.style.top = e.clientY + 10 + 'px';
  for (const el of d.area.querySelectorAll('.over,.before')) el.classList.remove('over', 'before');
  const target = document.elementFromPoint(e.clientX, e.clientY);
  d.zone = target?.closest(view === 'board' ? '.lane' : '.timeline');
  if (!d.zone) return;
  d.zone.classList.add('over');
  if (d.column) return;
  d.before = [...d.zone.querySelectorAll('[data-id]')].find(
    (el) => el !== d.item && e.clientY < el.getBoundingClientRect().top + el.offsetHeight / 2,
  );
  d.before?.classList.add('before');
});
async function finish(e) {
  const d = drag;
  if (!d || e.pointerId !== d.pointer) return;
  drag = null;
  interacting = false;
  document.body.classList.remove('dragging');
  d.copy?.remove();
  if (!d.moved) {
    resume();
    return;
  }
  down.until = Date.now() + 200;
  if (e.type !== 'pointerup' || (!d.change && !d.zone)) {
    render();
    resume();
    return;
  }
  if (d.column) return moveLane(+d.column.dataset.lane, +d.zone.dataset.lane);
  const rows = state.doc.rows.filter((t) => t !== d.task);
  const change = d.change || (view === 'board' ? { lane: +d.zone.dataset.lane } : {});
  const i = d.change
    ? state.doc.rows.indexOf(d.task)
    : d.before
      ? rows.indexOf(byId(d.before.dataset.id))
      : rows.length;
  rows.splice(i, 0, { ...d.task, ...change });
  try {
    await save({ ...state.doc, rows });
  } catch (e) {
    render();
    notice(e.message, true);
  }
}
window.addEventListener('pointerup', finish);
window.addEventListener('pointercancel', finish);
quickActions = () => [
  { icon: 'add', label: 'New task', run: () => edit() },
  { icon: 'projects', label: 'New project', run: () => editProject(true) },
  { icon: 'people', label: 'Workspace team', run: team },
];
findRecords = () =>
  state.doc.rows.map((t) => {
    const info = projects().find((p) => p.id === (t.project || 'main'));
    return {
      icon: 'tasks',
      label: t.title,
      note: info.name + ' · ' + lanes[t.lane] + ' · ' + who(t.owner),
      keywords: t.note,
      run: () => {
        changeProject(info.id);
        if (view === 'projects') history.pushState(null, '', '#board');
        render();
        edit(t);
      },
    };
  });
restorePage();
