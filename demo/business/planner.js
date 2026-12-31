const lanes = ['Backlog', 'In progress', 'Review', 'Done'],
  colors = ['#8294a6', '#577fe2', '#d7952a', '#219878'],
  priority = ['Low', 'Medium', 'High'];
// The chart always starts on a Monday, so weekends can be shaded by the grid.
const scales = { days: { unit: 38, days: 42, before: 1 }, weeks: { unit: 21, days: 112, before: 2 } };
let scale = 'weeks',
  critical = false;
const unit = () => scales[scale].unit;
const initialAnchor = () => weekday(-5 * (matchMedia('(max-width:700px)').matches ? 1 : scales[scale].before));
let view = 'board',
  person = '',
  anchor = initialAnchor(),
  drag;
const diff = (a, b) => Math.round((Date.parse(a) - Date.parse(b)) / 86400000);
function seed() {
  const [me, priya, tomas, jun, amara] = [state.me, -1, -2, -3, -4];
  const retreat = id(),
    website = id(),
    keys = new Map();
  const key = (name) => keys.get(name) || keys.set(name, id()).get(name);
  // Dates are working days from Monday of this week.
  const task = (name, title, lane, priority, start, end, owner, hours, depends = '', checks = [], note = '') => ({
    id: key(name),
    title,
    lane,
    priority,
    date: weekday(start),
    end: weekday(end),
    owner,
    hours,
    note,
    depends: depends.split(' ').filter(Boolean).map(key),
    checks: checks.map((label) => [label[0] === '*', label.replace('*', '')]),
  });
  const launch = [
    task('venue', 'Reserve the venue', 3, 2, -10, -8, priya, 4),
    task('palette', 'Choose the color palette', 3, 1, -9, -6, jun, 6),
    task('offers', 'Confirm opening offers', 2, 1, -4, -2, me, 3, '', ['*Compare nearby studios', '*Price the ten-class pass', 'Approve the first-month discount']),
    task('signs', 'Order window signage', 1, 2, -2, 3, tomas, 5, 'palette', ['*Measure the windows', '*Get two quotes', 'Approve the proof'], 'Get a proof before cutting vinyl.'),
    task('booking', 'Build the booking page', 1, 2, -3, 5, jun, 22, 'palette', ['*Set up class types', '*Connect card payments', 'Test mobile checkout', 'Verify confirmation email'], 'Include confirmation emails and a cancellation link.'),
    task('desk', 'Set up the front desk', 1, 1, 0, 5, amara, 8, 'venue', ['*Mount the tablet', 'Connect the receipt printer', 'Check in a test booking']),
    task('welcome', 'Proof the welcome pack', 0, 0, 2, 4, me, 4, 'offers', [], 'Check dates against the booking page.'),
    task('photos', 'Book a launch photographer', 0, 1, 4, 6, null, 2, '', [], 'Confirm rights to use the photos on our booking page.'),
    task('classes', 'Prepare the first-week schedule', 0, 1, 6, 9, priya, 6, 'booking desk'),
    task('training', 'Train the front desk team', 0, 2, 10, 10, amara, 8, 'desk classes'),
    task('soft', 'Soft opening for friends', 0, 2, 11, 12, me, 10, 'training signs', ['Invite 30 friends', 'Collect feedback cards']),
    task('open', 'Launch day', 0, 2, 13, 13, me, 8, 'soft photos welcome'),
  ].map((t) => ({ ...t, project: 'main' }));
  const trip = [
    task('lodges', 'Shortlist three lodges', 3, 1, -8, -5, priya, 5),
    task('diet', 'Collect dietary needs', 3, 0, -4, -2, amara, 2),
    task('budget', 'Agree the budget', 1, 2, -1, 2, me, 3, 'lodges', ['*Ask for group rates', 'Share the total with finance']),
    task('sessions', 'Plan workshop sessions', 1, 1, 0, 7, tomas, 9, '', ['*Collect topic ideas', 'Confirm two hosts', 'Write the agenda']),
    task('book', 'Book the lodge', 0, 2, 3, 4, priya, 2, 'budget'),
    task('coach', 'Arrange the coach', 0, 1, 5, 7, null, 2, 'book'),
    task('food', 'Order catering', 0, 1, 8, 10, amara, 3, 'diet book'),
    task('guide', 'Send the joining guide', 0, 1, 11, 13, priya, 4, 'sessions coach food'),
  ].map((t) => ({ ...t, project: retreat }));
  const site = [
    task('audit', 'Audit the current pages', 3, 1, -14, -11, jun, 8),
    task('talk', 'Interview five members', 3, 1, -12, -9, priya, 10),
    task('outline', 'Write page outlines', 2, 1, -5, -1, priya, 9, 'audit talk', ['*Home', '*Classes', 'Pricing']),
    task('home', 'Design the homepage', 1, 2, -3, 4, jun, 24, 'talk', ['*Pick a direction', '*Desktop layout', 'Mobile layout', 'Review with the team']),
    task('copy', 'Draft class descriptions', 1, 1, 0, 4, tomas, 8, 'audit'),
    task('shots', 'Photograph the studio', 0, 0, 5, 6, null, 5),
    task('build', 'Build the page templates', 0, 2, 5, 12, jun, 30, 'home outline'),
    task('access', 'Run an accessibility review', 0, 2, 13, 14, me, 6, 'build'),
    task('publish', 'Publish and redirect old links', 0, 2, 15, 15, jun, 3, 'access copy shots'),
  ].map((t) => ({ ...t, project: website }));
  const ordered = (list) => list.map((r, i) => ({ ...r, position: i + 1 }));
  return {
    projects: {
      put: ordered([
        { id: 'main', name: 'Studio launch' },
        { id: website, name: 'Website refresh' },
        { id: retreat, name: 'Spring retreat' },
      ]).map((p) => ({ ...p, order: [0, 1, 2, 3] })),
    },
    rows: { put: ordered([...launch, ...trip, ...site]) },
  };
}
function who(n) {
  const person = state.people.find((p) => p.id === n);
  if (!person) return 'Unassigned';
  if (person.sample) return person.name;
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
  state.people.map((p) => [p.id, p.name + (p.id === state.me ? ' (you)' : '') + (p.sample ? ' · sample' : ' · #' + p.id)]);
function avatar(owner) {
  const index = state.people.findIndex((p) => p.id === owner);
  return index < 0
    ? `<span class="avatar nobody">${glyph('user')}</span>`
    : `<span class="avatar" style="--who:var(--v${index % 5})">${esc(who(owner)[0].toUpperCase())}</span>`;
}
const byId = (key) => state.doc.rows.find((t) => t.id === key);
// Projects in a workspace share its members.
let project = 'main',
  filter = '',
  search = '',
  currentBoard;
const projects = () => state.doc.projects;
const nextPosition = (list) => 1 + Math.max(0, ...list.map((r) => r.position));
const projectInfo = () => projects().find((p) => p.id === project);
const tasksInProject = () => state.doc.rows.filter((t) => t.project === project);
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
const saveProject = (changes) => save({ projects: { put: [{ ...projectInfo(), ...changes }] } });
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
      if (!create) return saveProject({ name });
      const key = id();
      const created = { id: key, name, order: [0, 1, 2, 3], position: nextPosition(projects()) };
      await save({ projects: { put: [created] } });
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
const render = () => glide($('screen'), '.card[data-item]', paint);
function paint() {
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
  const all = tasksInProject(),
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
 <button id="team">${glyph('people')}Team (${state.people.filter((p) => !p.sample).length})</button>`;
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
 ${view === 'gantt' ? ganttTools(all) : ''}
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
  if (view === 'gantt') {
    document.querySelectorAll('[data-scale]').forEach(
      (el) =>
        (el.onclick = () => {
          scale = el.dataset.scale;
          anchor = initialAnchor();
          render();
          document.querySelector(`[data-scale="${scale}"]`).focus();
        }),
    );
    $('critical').onclick = () => {
      critical = !critical;
      render();
      $('critical').focus();
    };
    drawLinks();
  }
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
        await saveWithUndo(
          { rows: { put: [{ ...row, lane }] } },
          row.title + ' moved to ' + lanes[lane] + '.',
        );
        const card = [...document.querySelectorAll('.board .card')].find(
          (el) => el.dataset.id === row.id,
        );
        (card || document.querySelector('[data-lane="' + lane + '"] header'))?.focus();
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
        const all = state.doc.rows.filter((t) => t.project === p.id);
        const open = all.filter(pending),
          done = all.length - open.length,
          finish = all.map((t) => t.end).sort().at(-1),
          crew = [...new Set(open.map((t) => t.owner).filter(Boolean))],
          due = open.sort(byDue)[0];
        const facts = [
          [open.length, 'open', ''],
          [all.filter(late).length, 'overdue', 'bad'],
          [all.filter(blocked).length, 'blocked', 'amber'],
        ];
        return `<button data-project="${esc(p.id)}"><span class="row"><strong>${esc(p.name)}</strong><span class="grow"></span><span class="crew">${crew.map(avatar).join('')}</span></span>
 <progress aria-label="Completed" value="${done}" max="${all.length || 1}"></progress>
 <span class="row"><small>${done} of ${all.length} tasks done</small><span class="grow"></span><small>${finish ? 'Finishes ' + short(finish) : ''}</small></span>
 <span class="facts">${facts.map(([n, label, tone]) => `<span><b class="${n ? tone : ''}">${n}</b> ${label}</span>`).join('')}</span>
 <small>${due ? 'Next due ' + short(due.end) + ' · ' + esc(due.title) : 'No open tasks'}</small></button>`;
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
  if (t.checks?.length) {
    const done = t.checks.filter((c) => c[0]).length;
    labels.push(
      `<span class="steps" title="${done} of ${t.checks.length} steps done"><i style="--done:${done / t.checks.length}"></i>${done}/${t.checks.length}</span>`,
    );
  }
  return labels.length ? '<small class="bits">' + labels.join('') + '</small>' : '';
}
// Spread each open task's hours evenly over its remaining working days.
const capacity = 30;
function weeklyLoad() {
  const first = weekday(0),
    weeks = Array.from({ length: 6 }, (_, i) => plus(first, i * 7));
  const isWorkday = (d) => ![0, 6].includes(new Date(d + 'T12:00').getDay());
  const load = new Map([...state.people.map((p) => p.id), null].map((key) => [key, weeks.map(() => 0)]));
  for (const t of state.doc.rows) {
    if (!pending(t) || !t.hours) continue;
    const from = t.date > day(0) ? t.date : day(0),
      to = t.end > from ? t.end : from;
    let days = Array.from({ length: Math.min(400, diff(to, from) + 1) }, (_, i) => plus(from, i));
    days = days.filter(isWorkday).length ? days.filter(isWorkday) : days;
    for (const d of days) {
      const week = Math.floor(diff(d, first) / 7);
      if (week < weeks.length) (load.get(t.owner ?? null) || load.get(null))[week] += t.hours / days.length;
    }
  }
  const rows = [...load].filter(([key, hours]) => key === state.me || hours.some((h) => h >= 0.5));
  return `<section class="panel pad capacity"><h2>Hours by week, all projects</h2>
 <p>Open work spread over working days. Weeks above ${capacity} hours are marked ▲.</p><div class="scroll"><table><thead><tr><th>Person</th>${weeks.map((w, i) => `<th>${i ? short(w) : 'This week'}</th>`).join('')}</tr></thead><tbody>
 ${rows
   .map(
     ([key, hours]) =>
       `<tr><th scope="row"><span class="row">${avatar(key)}${esc(key ? who(key) : 'Unassigned')}</span></th>${hours
         .map((h) => {
           const n = Math.round(h);
           return `<td><span class="cell" style="--fill:${Math.min(1, h / capacity).toFixed(2)}">${n ? n + 'h' : '–'}${n > capacity ? ' <b title="Above capacity">▲</b>' : ''}</span></td>`;
         })
         .join('')}</tr>`,
   )
   .join('')}</tbody></table></div></section>`;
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
    weeklyLoad() +
    '<div class="scope"><h2>Open work in this project</h2><p>Bars compare total estimated hours. Select a task to reassign it.</p></div><div class="loads">' +
    groups
      .map(
        ({ p, assigned, hours }) => `
 <section class="panel pad"><div class="row"><h2 class="row">${avatar(p.id)}${esc(p.id ? who(p.id) : p.name)}</h2><strong>${hours}h</strong></div>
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
const order = () => projectInfo().order;
async function moveLane(from, to) {
  const next = [...order()];
  const target = next.indexOf(to);
  next.splice(next.indexOf(from), 1);
  next.splice(target, 0, from);
  try {
    if (from !== to) await saveProject({ order: next });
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
              ) => `<article class="card" data-id="${esc(t.id)}" data-item="${esc(t.id)}" aria-keyshortcuts="Shift+ArrowLeft Shift+ArrowRight" role="button" tabindex="0">
 <div class="row"><span class="priority p${t.priority}">${glyph('flag')}${priority[t.priority]}</span><span class="handle">${glyph('drag')}</span></div>
 <h3>${esc(t.title)}</h3>
 ${details(t)}
 <div class="row"><span class="person" title="${esc(who(t.owner))}">${avatar(t.owner)}${esc(t.owner === state.me ? 'You' : who(t.owner))}</span>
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
// The chain that decides the finish date: from the last task to end, step back
// through whichever predecessor ends latest.
function criticalPath(all) {
  const chain = [];
  let t = [...all].sort((a, b) => b.end.localeCompare(a.end) || (b.depends?.length || 0) - (a.depends?.length || 0))[0];
  while (t) {
    chain.unshift(t);
    t = predecessors(t).sort((a, b) => b.end.localeCompare(a.end))[0];
  }
  return chain;
}
function ganttTools(all) {
  const chain = criticalPath(all);
  return `<div class="actions scope gantt-tools"><button id="prev" aria-label="Previous week">←</button><button id="today">Today</button><button id="next" aria-label="Next week">→</button>
 <span class="segments" role="group" aria-label="Scale">${['days', 'weeks'].map((k) => `<button data-scale="${k}" aria-pressed="${k === scale}">${k === 'days' ? 'Days' : 'Weeks'}</button>`).join('')}</span>
 <button id="critical" aria-pressed="${critical}">${glyph('flag')}Critical path</button>
 <span class="grow"></span><span class="legend">${lanes.map((l, i) => `<span class="stage" style="--color:${colors[i]}">${l}</span>`).join('')}</span></div>
 <p class="hint">${
   critical && chain.length
     ? `<b>${chain.length} ${chain.length === 1 ? 'task decides' : 'tasks decide'} the ${short(chain.at(-1).end)} finish:</b> ${chain.map((t) => esc(t.title)).join(' → ')}`
     : 'Drag a bar to reschedule. Tasks that depend on it move too. Pull either end to change its length.'
 }</p>`;
}
const ROW = 44;
const barStyle = (s, e) => {
  const left = diff(s, anchor) * unit();
  return { left: left + 'px', width: Math.max(8, (diff(e, s) + 1) * unit() - 2) + 'px' };
};
function timeline(tasks) {
  const { days } = scales[scale];
  const chain = new Set(critical ? criticalPath(tasksInProject()).map((t) => t.id) : []);
  const today = (diff(day(0), anchor) + 0.5) * unit();
  const heads =
    scale === 'days'
      ? Array.from({ length: days }, (_, i) => {
          const d = plus(anchor, i),
            w = i % 7;
          return `<time class="${d === day(0) ? 'today' : w > 4 ? 'off' : ''}"><small>${['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'][w]}</small>${d.endsWith('-01') ? short(d) : d.slice(-2)}</time>`;
        })
      : Array.from({ length: days / 7 }, (_, i) => {
          const d = plus(anchor, i * 7);
          return `<time class="week ${d === weekday(0) ? 'today' : ''}"><small>${d === weekday(0) ? 'This week' : 'Week of'}</small>${short(d)}</time>`;
        });
  return `<div class="panel timeline ${critical ? 'tracing' : ''}" style="--u:${unit()}px;--row:${ROW}px;--days:${days};--today:${today}px">
 <div class="dates"><div class="task">${short(anchor)} · ${anchor.slice(0, 4)}</div>${heads.join('')}</div>
 <div class="gantt-body"><svg id="links" width="${days * unit()}" height="${tasks.length * ROW}" aria-hidden="true"></svg>
 ${tasks
   .map((t) => {
     const { left, width } = barStyle(t.date, t.end);
     const done = t.lane === 3 ? 1 : t.checks?.length ? t.checks.filter((c) => c[0]).length / t.checks.length : 0;
     return `<div class="gantt-row" data-id="${esc(t.id)}"><button class="task"><i>${glyph('drag')}</i><span>${esc(t.title)}</span></button><div class="track">
 <div class="bar ${chain.has(t.id) ? 'critical' : ''} ${late(t) ? 'late' : ''}" title="${esc(t.title + ' · ' + who(t.owner) + ' · ' + short(t.date) + ' to ' + short(t.end) + ' · ' + lanes[t.lane])}" style="--color:${colors[t.lane]};--done:${done};left:${left};width:${width}"><i data-edge="date"></i><strong>${esc(t.title)}</strong>${parseInt(width) > 96 ? avatar(t.owner) : ''}<i data-edge="end"></i></div></div></div>`;
   })
   .join('')}</div></div>`;
}
// Arrows from each task to those that wait for it. plan holds dates being dragged.
function drawLinks(plan = new Map()) {
  const rows = [...document.querySelectorAll('.gantt-row')].map((el) => el.dataset.id);
  const chain = critical ? criticalPath(tasksInProject()).map((t) => t.id) : [];
  const dates = (t) => plan.get(t.id) || t;
  let paths = '';
  rows.forEach((key, to) => {
    const t = byId(key);
    for (const p of predecessors(t)) {
      const from = rows.indexOf(p.id);
      if (from < 0) continue;
      const x1 = (diff(dates(p).end, anchor) + 1) * unit() - 2,
        x2 = diff(dates(t).date, anchor) * unit(),
        y1 = (from + 0.5) * ROW,
        y2 = (to + 0.5) * ROW,
        side = Math.sign(to - from),
        out = x1 + 7;
      const conflict = dates(t).date <= dates(p).end && pending(p);
      // Step sideways between rows when there is no room to turn before the bar.
      const d =
        x2 - x1 >= 12
          ? `M${x1} ${y1}H${out}V${y2}H${x2 - 1}`
          : `M${x1} ${y1}H${out}V${y2 - side * (ROW / 2)}H${x2 - 9}V${y2}H${x2 - 1}`;
      const at = chain.indexOf(p.id);
      const tone = conflict ? 'clash' : at >= 0 && chain[at + 1] === t.id ? 'critical' : '';
      paths += `<path class="${tone}" d="${d}"/><path class="tip ${tone}" d="M${x2} ${y2}l-6 -4v8z"/>`;
    }
  });
  $('links').innerHTML = paths;
}
// Moving a task later pushes the open tasks that wait for it, and theirs in turn.
function cascade(task, change) {
  const plan = new Map([[task.id, change]]),
    queue = [task];
  while (queue.length) {
    const before = queue.shift(),
      end = plan.get(before.id).end;
    if (end <= before.end) continue;
    for (const t of state.doc.rows) {
      if (!pending(t) || !t.depends?.includes(before.id)) continue;
      const now = plan.get(t.id) || t;
      if (now.date > end) continue;
      const n = diff(end, now.date) + 1;
      plan.set(t.id, { date: plus(now.date, n), end: plus(now.end, n) });
      queue.push(t);
    }
  }
  return plan;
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
    position: nextPosition(state.doc.rows),
  };
  const others = tasksInProject().filter((item) => item !== t);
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
      await save({ rows: { put: [updated] } });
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
          await saveWithUndo(
            {
              rows: {
                gone: [t.id],
                put: successors.map((r) => ({ ...r, depends: r.depends.filter((key) => key !== t.id) })),
              },
            },
            t.title + ' deleted.',
          );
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
    const n = Math.round((e.clientX - d.x + d.area.scrollLeft - d.scroll) / unit());
    let s = plus(d.task.date, d.edge === 'end' ? 0 : n),
      f = plus(d.task.end, d.edge === 'date' ? 0 : n);
    if (s > f) {
      if (d.edge === 'date') s = f;
      else f = s;
    }
    d.change = { date: s, end: f };
    d.plan = cascade(d.task, d.change);
    for (const row of d.area.querySelectorAll('.gantt-row')) {
      const t = d.plan.get(row.dataset.id) || byId(row.dataset.id);
      Object.assign(row.querySelector('.bar').style, barStyle(t.date, t.end));
      row.classList.toggle('pushed', d.plan.has(row.dataset.id) && row !== d.item);
    }
    d.bar.querySelector('strong').textContent = short(s) + ' – ' + short(f);
    drawLinks(d.plan);
    return;
  }
  if (!d.copy) {
    d.copy = d.item.matches('.card') ? d.item.cloneNode(true) : document.createElement('div');
    d.copy.classList.add('card', 'drag-copy');
    d.copy.removeAttribute('data-item');
    if (d.item.matches('.card')) {
      d.copy.style.width = d.item.offsetWidth + 'px';
      d.item.classList.add('lifted');
    } else d.copy.textContent = d.column ? lanes[+d.column.dataset.lane] : d.task.title;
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
// Moving a task writes only that task, with a position between its neighbors.
// Halving a gap runs out eventually, and then the project is numbered again.
function placeBefore(task, next) {
  const others = tasksInProject().filter((t) => t.id !== task.id);
  const at = next ? others.indexOf(next) : others.length;
  const low = others[at - 1]?.position ?? 0,
    high = next ? next.position : low + 2,
    position = (low + high) / 2;
  if (low < position && position < high) return [{ ...task, position }];
  return others.toSpliced(at, 0, task).map((t, i) => ({ ...t, position: i + 1 }));
}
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
  const { task } = d;
  let put, message;
  if (d.change) {
    if ([...d.plan.values()].some((t) => t.end > '2100-12-31' || t.date < '2000-01-01')) {
      render();
      return notice('This exceeds the date range.', true);
    }
    if (d.change.date === task.date && d.change.end === task.end) return render();
    put = state.doc.rows.filter((t) => d.plan.has(t.id)).map((t) => ({ ...t, ...d.plan.get(t.id) }));
    const others = d.plan.size - 1;
    message = `${task.title} is now ${short(d.change.date)} to ${short(d.change.end)}${others ? `, with ${others} dependent ${others === 1 ? 'task' : 'tasks'} moved` : ''}.`;
  } else {
    const lane = view === 'board' ? +d.zone.dataset.lane : task.lane;
    put = placeBefore({ ...task, lane }, d.before && byId(d.before.dataset.id));
    message = lane === task.lane ? task.title + ' reordered.' : `${task.title} moved to ${lanes[lane]}.`;
  }
  try {
    await saveWithUndo({ rows: { put } }, message);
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
    const info = projects().find((p) => p.id === t.project);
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
