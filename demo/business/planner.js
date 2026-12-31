const lanes = ['Backlog', 'In progress', 'Review', 'Done'],
  colors = ['#8294a6', '#577fe2', '#d7952a', '#219878'],
  priority = ['Low', 'Medium', 'High'];
let view = 'board',
  person = '',
  anchor = day(-6),
  drag;
const diff = (a, b) => Math.round((Date.parse(a) - Date.parse(b)) / 86400000);
const seed = () => ({
  name: 'Studio launch',
  rows: [
    ['Book launch photographer', 0, 1, 3, 6],
    ['Prepare first-week schedule', 0, 0, 6, 11],
    ['Order window signage', 0, 2, 2, 5],
    ['Build the booking page', 1, 2, -2, 3],
    ['Set up front desk', 1, 1, 0, 4],
    ['Confirm opening offers', 2, 1, -3, 1],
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
    note: '',
  })),
});
const who = (n) => state.people.find((p) => p.id === n)?.name || 'Unassigned';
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
function render() {
  const list = state.doc.rows.filter((t) => !person || String(t.owner ?? 'none') === person);
  const prior = document.querySelector('.board,.timeline'),
    offset = prior?.scrollLeft || 0,
    top = prior?.scrollTop || 0;
  $('screen').innerHTML =
    '<div class="toolbar planner-head"><div><div class="eyebrow">Project planner</div><h1>' +
    esc(state.doc.name) +
    '</h1><p>' +
    state.doc.rows.filter((t) => t.lane === 3).length +
    ' of ' +
    state.doc.rows.length +
    ' complete · ' +
    state.people.length +
    ' member' +
    (state.people.length === 1 ? '' : 's') +
    '</p></div><div class="actions"><select aria-label="Switch board" id="boards">' +
    options(
      state.boards.map((b) => [b.id, b.mine ? 'My project' : b.name + ' · #' + b.id]),
      state.board,
    ) +
    '</select><button id="team">Team</button><button class="primary" id="add">+ New task</button></div></div>' +
    '<div class="filters"><div class="tabs"><button id="board" aria-pressed="' +
    (view === 'board') +
    '">Kanban</button><button id="gantt" aria-pressed="' +
    (view === 'gantt') +
    '">Gantt</button></div><select aria-label="Assignee" id="person">' +
    options([['', 'All assignees'], ['none', 'Unassigned'], ...people()], person) +
    '</select><span class="grow"></span>' +
    (view === 'board'
      ? '<small>Drag cards or columns. Select a task to edit.</small>'
      : '<button id="prev" aria-label="Previous week">←</button><button id="today">Today</button><button id="next" aria-label="Next week">→</button>') +
    '</div>' +
    (view === 'board' ? kanban(list) : timeline(list));
  const area = document.querySelector('.board,.timeline');
  area.scrollLeft = offset;
  area.scrollTop = top;
  $('boards').onchange = (e) => {
    person = '';
    start(+e.target.value);
  };
  $('person').onchange = (e) => {
    person = e.target.value;
    render();
  };
  $('team').onclick = team;
  $('add').onclick = () => edit();
  for (const v of ['board', 'gantt'])
    $(v).onclick = () => {
      view = v;
      render();
      document.querySelector('.board,.timeline').scrollLeft = 0;
    };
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
        anchor = n ? plus(anchor, n) : day(-6);
        render();
        document.querySelector('.timeline').scrollLeft = 0;
      };
  area.onpointerdown = down;
  area.onclick = (e) => {
    if (Date.now() < (down.until || 0)) return;
    const key = e.target.closest('[data-id]')?.dataset.id;
    if (key) edit(byId(key));
  };
  area.onkeydown = (e) => {
    if (e.target.matches('.lane header') && ['ArrowRight', 'ArrowLeft'].includes(e.key)) {
      e.preventDefault();
      const from = +e.target.parentElement.dataset.lane;
      const to = order()[order().indexOf(from) + (e.key === 'ArrowRight' ? 1 : -1)];
      if (to !== undefined)
        moveLane(from, to).then(() =>
          document.querySelector('[data-lane="' + from + '"] header')?.focus(),
        );
    }
    if (e.key === 'Enter' && e.target.classList.contains('card')) edit(byId(e.target.dataset.id));
  };
}
const order = () => state.doc.order || [0, 1, 2, 3];
async function moveLane(from, to) {
  const next = [...order()];
  const target = next.indexOf(to);
  next.splice(next.indexOf(from), 1);
  next.splice(target, 0, from);
  try {
    if (from !== to) await save({ ...state.doc, order: next });
    else render();
  } catch (e) {
    render();
    notice(e.message, true);
  }
  resume();
}
function kanban(tasks) {
  return (
    '<div class="board">' +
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
              (t) =>
                '<article class="card" data-id="' +
                esc(t.id) +
                '" role="button" tabindex="0"><div class="row"><span class="tag ' +
                (t.priority === 2 ? 'warn' : '') +
                '">' +
                priority[t.priority] +
                '</span><span class="handle">⠿</span></div><h3>' +
                esc(t.title) +
                '</h3><div class="row"><span class="person"><span class="avatar">' +
                (t.owner ? esc(who(t.owner)[0].toUpperCase()) : '+') +
                '</span>' +
                esc(who(t.owner)) +
                '</span><time class="' +
                (t.end < day(0) && i !== 3 ? 'bad' : '') +
                '">' +
                short(t.end) +
                '</time></div></article>',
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
          '"><button class="task"><i>⠿</i><span>' +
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
    'Project team',
    '<p>' +
      people()
        .map((p) => esc(p[1]))
        .join('<br>') +
      '</p>' +
      fields([
        'Project name',
        '<input required maxlength="60" name="name" value="' + esc(state.doc.name) + '">',
      ]) +
      '<p>Members can see each other’s demo usernames and edit all tasks. Share only sample data.</p>' +
      code,
    'Save',
    async (f) => save({ ...state.doc, name: f.name.trim() }),
    '<button type="button" id="join">Join another project</button>',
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
      'Join a project',
      '<p>Your demo username will be visible to project members. You can switch back to your board at any time.</p>' +
        fields(['Invite code', '<input name="code" required autocomplete="off">']),
      'Join project',
      async (f) => {
        const v = await api('join', { code: f.code.trim() });
        person = '';
        await start(v.board);
      },
    );
}
function edit(t, lane = 0) {
  const row = t || {
    id: id(),
    title: '',
    lane,
    priority: 1,
    note: '',
    owner: person && person !== 'none' ? +person : null,
    date: day(0),
    end: day(2),
  };
  modal(
    t ? 'Edit task' : 'New task',
    fields(
      ['Task', '<input name="title" required maxlength="100" value="' + esc(row.title) + '">'],
      [
        'Assign to',
        '<select name="owner">' +
          options([['', 'Unassigned'], ...people()], row.owner ?? '') +
          '</select>',
      ],
    ) +
      '<div class="pair">' +
      fields(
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
      fields(['Notes', '<textarea maxlength="500" name="note">' + esc(row.note) + '</textarea>']),
    t ? 'Save task' : 'Add task',
    async (f) => {
      if (f.date > f.end) throw Error('Choose a due date on or after the start date.');
      const updated = {
        ...row,
        ...f,
        title: f.title.trim(),
        owner: +f.owner || null,
        lane: +f.lane,
        priority: +f.priority,
      };
      await save({
        ...state.doc,
        rows: t ? state.doc.rows.map((r) => (r === t ? updated : r)) : [...state.doc.rows, updated],
      });
    },
    t ? '<button id="remove" type="button" class="bad">Delete</button>' : '',
  );
  if (t)
    $('remove').onclick = async () => {
      if (confirm('Delete this task?'))
        try {
          await save({ ...state.doc, rows: state.doc.rows.filter((r) => r !== t) });
          dlg.close();
        } catch (e) {
          $('warn').textContent = e.message;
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
start();
