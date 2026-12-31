// SKU, name, bin, opening units, reorder point, unit cost in cents, units used per week.
const catalog = [
  ['LB-100', 'Linen storage bin', 'A-02', 22, 6, 1750, 2.6],
  ['LT-200', 'Brass desk lamp', 'A-04', 30, 6, 5200, 2],
  ['LB-140', 'Seagrass basket', 'A-05', 26, 8, 2400, 1.9],
  ['LT-310', 'Arc floor lamp', 'A-07', 12, 3, 14800, 0.8],
  ['BK-020', 'Canvas tote', 'A-10', 60, 20, 900, 5],
  ['CR-045', 'Cable reel', 'B-02', 18, 5, 2150, 1.1],
  ['SC-008', 'Wood screw box', 'B-03', 140, 30, 620, 9],
  ['GL-015', 'Wood glue', 'B-05', 40, 12, 780, 3],
  ['SB-112', 'Birch shelf bracket', 'B-07', 90, 24, 1495, 7],
  ['SB-130', 'Steel shelf bracket', 'B-08', 70, 20, 1150, 4],
  ['CL-010', 'Cable clip set', 'B-11', 96, 24, 435, 10],
  ['CB-810', 'USB-C cable', 'C-01', 84, 20, 630, 9.5],
  ['CB-820', 'HDMI cable', 'C-02', 45, 10, 890, 2.4],
  ['CH-065', '65 W charger', 'C-04', 38, 12, 3200, 3.5],
  ['MS-100', 'Walnut monitor stand', 'C-07', 22, 4, 7900, 1.5],
  ['PL-205', 'Felt desk mat', 'C-09', 34, 6, 2600, 2.4],
  ['HD-050', 'Headphone stand', 'C-11', 24, 6, 2950, 1.3],
  ['NB-501', 'Dot grid notebook', 'C-12', 140, 40, 480, 14],
  ['PF-210', 'Picture frame', 'D-01', 64, 15, 1650, 6],
  ['PF-220', 'Poster rail', 'D-02', 30, 8, 2250, 1.7],
  ['WH-701', 'Steel wall hook', 'D-03', 80, 15, 550, 5],
  ['WC-300', 'Oak wall clock', 'D-06', 16, 4, 5400, 1],
  ['PN-400', 'Cork pinboard', 'D-08', 22, 6, 3100, 1.4],
  ['TR-204', 'Oak desk tray', 'D-10', 36, 8, 1920, 2.2],
];
function seed() {
  const events = [];
  const add = (ago, row) => events.push({ ago, row });
  catalog.forEach(([sku, name, bin, qty, min, cost, rate], i) => {
    add(-70, { sku, name, bin, qty, min, cost });
    [1.1, 0.8, 1.2, 0.9, 1].forEach((share, n) =>
      add(-68 + n * 14 + (i % 12), { sku, qty: -Math.round(rate * 2 * share), memo: 'Order ' + (4100 + n * 97 + i * 3) }),
    );
  });
  const order = (po, supplier, ordered, due, lines, received) => {
    for (const [sku, units] of lines)
      add(ordered, { sku, po, supplier, due: day(due), kind: 'order', qty: 0, ordered: units, memo: supplier });
    for (const [sku, units, ago] of received)
      add(ago, { sku, po, kind: 'receipt', qty: units, memo: 'Packing slip ' + (700 + ago) });
  };
  order('PO-1001', 'Northline Supply', -48, -38, [['NB-501', 60], ['CL-010', 40]], [['NB-501', 60, -37], ['CL-010', 40, -37]]);
  order('PO-1002', 'Harbor Textiles', -34, -24, [['LB-100', 14], ['PL-205', 12]], [['LB-100', 14, -25], ['PL-205', 12, -25]]);
  order('PO-1003', 'Northline Supply', -20, -5, [['PF-210', 40], ['SB-112', 60]], [['PF-210', 8, -6]]);
  order('PO-1004', 'Fenwick Electric', -6, 4, [['CB-810', 80]], []);
  order('PO-1005', 'Harbor Textiles', -16, -2, [['BK-020', 50]], []);
  add(-14, { sku: 'BK-020', po: 'PO-1005', kind: 'cancel', qty: 0, memo: 'Color discontinued' });
  for (const sku of ['WH-701', 'GL-015', 'CB-820']) add(-29, { sku, kind: 'count', memo: 'Monthly count' });
  // Replay in date order, so nothing ships that was not on the shelf.
  const stock = {},
    rows = [];
  for (const { ago, row } of events.sort((a, b) => a.ago - b.ago)) {
    const have = stock[row.sku] || 0;
    if (row.kind === 'count') Object.assign(row, { count: have - 1, qty: -1 });
    else if (row.qty < 0) row.qty = -Math.min(have, -row.qty);
    if (row.memo && !row.kind && !row.qty) continue;
    stock[row.sku] = have + row.qty;
    rows.push({ id: id(), date: day(ago), ...row });
  }
  return { rows };
}
let filter = '',
  statusFilter = '',
  fromDate = '',
  toDate = '';
const sum = (rows, fn) => rows.reduce((s, row) => s + fn(row), 0);
const signed = (n) => (n > 0 ? '+' + n : String(n));
const match = (...values) => values.join(' ').toLowerCase().includes(filter.trim().toLowerCase());
const itemLabel = (i) => `<b>${esc(i.name)}</b><small>${esc(i.sku)} · ${esc(i.bin)}</small>`;
const days = (from, to) => Math.round((Date.parse(to) - Date.parse(from)) / 86400000);
const entryType = (r) =>
  ({ count: 'Cycle count', order: 'Order', receipt: 'PO receipt', cancel: 'Cancellation', move: 'Bin move' })[r.kind] ||
  (r.name ? 'Opening' : r.qty > 0 ? 'Receipt' : 'Issue');
function inventory() {
  const items = new Map(),
    orders = new Map(),
    events = [];
  for (const row of state.doc.rows) {
    const { sku, kind, po, qty } = row;
    if (row.name) items.set(sku, { ...row, qty: 0, inbound: 0 });
    const i = items.get(sku);
    i.qty += qty;
    if (kind === 'move') i.bin = row.bin;
    if (kind === 'order') {
      if (!orders.has(po))
        orders.set(po, { po, supplier: row.supplier, due: row.due, date: row.date, lines: [] });
      orders.get(po).lines.push({ item: i, units: row.ordered, received: 0, open: row.ordered });
      i.inbound += row.ordered;
    } else if (kind === 'receipt' || kind === 'cancel') {
      const l = orders.get(po).lines.find((l) => l.item.sku === sku);
      const closed = kind === 'cancel' ? l.open : qty;
      i.inbound -= closed;
      l.open -= closed;
      l.received += qty;
    }
    events.push({ ...row, item: i, balance: i.qty, type: entryType(row) });
  }
  const all = [...items.values()];
  for (const i of all) {
    const own = events.filter((e) => e.sku === i.sku);
    const tracked = Math.min(56, Math.max(1, days(own[0].date, day(0))));
    const recent = own.filter((e) => e.type === 'Issue' && e.date > day(-tracked));
    i.moves = own;
    i.daily = -sum(recent, (e) => e.qty) / tracked;
    i.cover = i.daily ? Math.floor(i.qty / i.daily) : Infinity;
    // Reorder at the set level, or sooner if stock and deliveries will not last two weeks.
    const position = i.qty + i.inbound,
      target = Math.max(1, i.min * 2, Math.ceil(i.daily * 42));
    i.suggest = position <= Math.max(i.min, i.daily * 14) ? target - position : 0;
    i.suggest = Math.max(0, Math.min(1000000 - position, i.suggest));
  }
  return {
    all,
    items,
    events: events.reverse(),
    orders: [...orders.values()].reverse().map((o) => {
      const open = sum(o.lines, (l) => l.open),
        received = sum(o.lines, (l) => l.received),
        units = sum(o.lines, (l) => l.units);
      return {
        ...o,
        open,
        received,
        units,
        late: open > 0 && o.due < day(0),
        status: open ? (received ? 'Partial' : 'Open') : received === units ? 'Received' : 'Canceled',
      };
    }),
  };
}
const choices = (list, value) =>
  list.map((v) => `<option ${v === value ? 'selected' : ''}>${esc(v)}</option>`).join('');
function route() {
  if (dlg.open) dlg.close();
  filter = new URLSearchParams(location.hash.split('?')[1] || '').get('q') || '';
  statusFilter = fromDate = toDate = '';
  if (state?.doc) {
    render();
    window.scrollTo(0, 0);
  }
}
window.addEventListener('hashchange', route);
route();
async function append(rows) {
  if (rows.length + state.doc.rows.length > 500) throw Error('This demo holds 500 journal lines.');
  await save({ rows: [...state.doc.rows, ...rows.map((r) => ({ ...r, id: id(), date: day(0) }))] });
}
function render() {
  const views = [
    ['stock', 'Stock on hand'],
    ['map', 'Floor map'],
    ['orders', 'Purchasing'],
    ['scan', 'Scan barcode', 'scan'],
    ['labels', 'Shelf labels', 'grid'],
    ['events', 'Activity'],
  ];
  const [mode, title] = views.find((v) => v[0] === location.hash.slice(1).split('?')[0]) || views[0];
  workspaceNav(views, mode);
  $('screen').onclick = null;
  if (mode === 'map') return renderMap();
  if (mode === 'scan') return renderScanner();
  if (mode === 'labels') return renderLabels();
  const { all, items, orders, events } = inventory();
  const toBuy = all.filter((i) => i.suggest),
    open = orders.filter((o) => o.open),
    late = open.filter((o) => o.late);
  const stock = mode === 'stock',
    purchasing = mode === 'orders';
  const filters = stock
    ? ['All stock', 'Reorder', 'Out of stock', 'On order']
    : purchasing
      ? ['All orders', 'Outstanding', 'Overdue', 'Received', 'Canceled']
      : [
          'All activity',
          'Opening',
          'Receipt',
          'Issue',
          'Cycle count',
          'Order',
          'PO receipt',
          'Cancellation',
          'Bin move',
        ];
  $('screen').innerHTML = `
 <div class="toolbar"><div><h1>${title}</h1></div>
 <div class="actions"><button id="export" aria-label="Export CSV" title="Export CSV">${glyph('download')}<span>Export CSV</span></button>${stock ? '<button id="count">Cycle count</button>' : ''}${mode !== 'events' ? `<button class="${purchasing ? 'primary' : ''}" id="order" aria-label="New purchase order">+ <span>Purchase </span>order</button>` : ''}${stock ? '<button class="primary" id="add">+ New item</button>' : ''}</div></div>
 <section class="stats" id="stats"></section>
 <div class="filters">
 ${findField('query', stock ? 'Find item, SKU or bin' : purchasing ? 'Order, supplier or SKU' : 'Item, SKU or reference')}
 <select id="status" aria-label="Filter records">${choices(filters, statusFilter)}</select>
 ${mode === 'events' ? `<label>From <input type="date" id="from" value="${fromDate}"></label><label>To <input type="date" id="to" value="${toDate}"></label>` : ''}
 <span class="grow"></span><small id="resultCount" role="status"></small>
 </div>
 <div id="callout"></div><section class="panel" id="stockList"></section>`;
  if (stock)
    metrics([
      ['wallet', 'Stock value', money(sum(all, (i) => i.qty * i.cost))],
      ['box', 'Units on hand', sum(all, (i) => i.qty).toLocaleString()],
      ['warn', 'Reorder now', toBuy.length + ' SKUs', toBuy.length > 0],
      ['truck', 'Inbound units', sum(all, (i) => i.inbound).toLocaleString()],
    ]);
  if (purchasing)
    metrics([
      [
        'wallet',
        'Outstanding value',
        money(sum(open, (o) => sum(o.lines, (l) => l.open * l.item.cost))),
      ],
      ['orders', 'Open orders', open.length],
      ['clock', 'Overdue', late.length, late.length > 0],
      ['truck', 'Inbound units', sum(all, (i) => i.inbound)],
    ]);
  $('query').value = filter;
  $('query').oninput = (e) => {
    filter = e.target.value;
    list();
  };
  $('status').onchange = (e) => {
    statusFilter = e.target.selectedIndex ? e.target.value : '';
    list();
  };
  if (!stock && !purchasing) {
    $('from').onchange = (e) => {
      fromDate = e.target.value;
      list();
    };
    $('to').onchange = (e) => {
      toDate = e.target.value;
      list();
    };
  }
  if (stock) $('add').onclick = () => adjust();
  if ($('order')) $('order').onclick = () => purchase(all, orders, []);
  const sorters = stock
    ? [(r) => r.name, (r) => r.qty, null, (r) => Math.min(r.cover, 1e9), (r) => r.inbound, (r) => r.min, (r) => r.qty * r.cost]
    : purchasing
      ? [
          (r) => r.po,
          (r) => r.due,
          (r) => r.status,
          (r) => r.received,
          (r) => sum(r.lines, (l) => l.units * l.item.cost),
        ]
      : [
          (r) => r.item.name,
          (r) => r.date,
          (r) => r.type,
          (r) => r.po || r.memo || '',
          (r) => r.qty,
          (r) => r.balance,
        ];
  function list() {
    $('callout').innerHTML = '';
    const bind = (attr, fn) =>
      document
        .querySelectorAll('[data-' + attr + ']')
        .forEach((el) => (el.onclick = () => fn(el.dataset[attr])));
    function table(rows, heads, columns, filename, headers, convert) {
      orderRows(mode, rows, sorters);
      $('stockList').innerHTML = rows.length
        ? `<table><thead><tr>${heads.map((h) => `<th>${h}</th>`).join('')}</tr></thead>
 <tbody>${rows
   .map(
     (row, index) =>
       `<tr>${columns(row, index)
         .map((col, k) => `<td data-label="${heads[k]}">${col}</td>`)
         .join('')}</tr>`,
   )
   .join('')}</tbody></table>`
        : `<p class="empty">${purchasing && !orders.length ? 'No purchase orders yet. Use + Purchase order to record incoming stock.' : 'No matches. Try a different search or filter.'}</p>`;
      orderHead(mode, $('stockList'), sorters, list);
      $('resultCount').textContent =
        rows.length + ' ' + (stock ? 'items' : purchasing ? 'orders' : 'entries');
      $('export').disabled = !rows.length;
      $('export').onclick = () => download(filename, [headers, ...rows.flatMap(convert)]);
    }
    if (stock) {
      const shown = all.filter(
        (i) =>
          match(i.name, i.sku, i.bin) &&
          (!statusFilter ||
            { Reorder: i.suggest, 'Out of stock': !i.qty, 'On order': i.inbound }[statusFilter]),
      );
      const needed = shown.filter((i) => i.suggest);
      if (needed.length) {
        $('callout').innerHTML =
          `<div class="banner">${glyph('truck')}<div><b>${needed.length} ${needed.length === 1 ? 'item needs' : 'items need'} replenishment</b><small>Suggested order · ${sum(needed, (i) => i.suggest)} units · ${money(sum(needed, (i) => i.suggest * i.cost))}</small></div><button id="reorder">Review order ${glyph('arrow')}</button></div>`;
        $('reorder').onclick = () => purchase(all, orders, needed);
      }
      $('count').disabled = !shown.length;
      $('count').onclick = () => countStock(shown);
      table(
        shown,
        ['Item / Bin', 'On hand', 'Ten weeks', 'Lasts', 'Inbound', 'Reorder at', 'Value', 'Actions'],
        (i) => [
          `<button class="product" data-product="${esc(i.sku)}">${productMark(i)}<span>${itemLabel(i)}</span></button>`,
          `<span class="tag ${!i.qty ? 'warn' : i.qty <= i.min ? 'low' : 'ok'}">${i.qty}${!i.qty ? ' · Out' : i.qty <= i.min ? ' · Low' : ''}</span>`,
          sparkline(i),
          `<span class="${i.qty && i.cover < 14 ? 'bad' : ''}">${coverText(i)}</span>`,
          i.inbound || '—',
          i.min,
          money(i.qty * i.cost),
          `<div class="actions"><button data-move="${esc(i.sku)}">Adjust</button><button class="historyBtn" title="Movement history" aria-label="History for ${esc(i.name)}" data-history="${esc(i.sku)}">${glyph('history')}</button></div>`,
        ],
        'inventory',
        [
          'SKU',
          'Item',
          'Bin',
          'Quantity',
          'Reorder at',
          'Inbound',
          'Suggested order',
          'Days of cover',
          'Unit cost USD',
          'Value USD',
        ],
        (i) => [
          [
            i.sku,
            i.name,
            i.bin,
            i.qty,
            i.min,
            i.inbound,
            i.suggest,
            Number.isFinite(i.cover) ? i.cover : '',
            (i.cost / 100).toFixed(2),
            ((i.qty * i.cost) / 100).toFixed(2),
          ],
        ],
      );
      bind('product', (sku) => product(items.get(sku)));
      bind('move', (sku) => adjust(items.get(sku)));
      bind('history', (sku) => (location.hash = 'events?q=' + encodeURIComponent(sku)));
    } else if (purchasing) {
      const shown = orders.filter(
        (o) =>
          match(o.po, o.supplier, ...o.lines.flatMap((l) => [l.item.sku, l.item.name])) &&
          (!statusFilter ||
            (statusFilter === 'Outstanding'
              ? o.open
              : statusFilter === 'Overdue'
                ? o.late
                : o.status === statusFilter)),
      );
      table(
        shown,
        ['Order / Supplier', 'Expected', 'Status', 'Received', 'Order total', 'Actions'],
        (o, j) => [
          `<b>${esc(o.po)}</b><small>${esc(o.supplier)}</small>`,
          `<span class="${o.late ? 'bad' : ''}">${o.due}${o.late ? ' · Late' : ''}</span>`,
          `<span class="tag">${o.status}</span>`,
          o.received + ' / ' + o.units,
          money(sum(o.lines, (l) => l.units * l.item.cost)),
          `<div class="actions"><button data-details="${j}">Details</button>${o.open ? `<button class="primary" data-receive="${j}">Receive</button>` : ''}</div>`,
        ],
        'purchase-orders',
        [
          'PO',
          'Supplier',
          'Ordered on',
          'Due',
          'SKU',
          'Item',
          'Units',
          'Received',
          'Outstanding',
          'Cost USD',
          'Status',
        ],
        (o) =>
          o.lines.map((l) => [
            o.po,
            o.supplier,
            o.date,
            o.due,
            l.item.sku,
            l.item.name,
            l.units,
            l.received,
            l.open,
            (l.item.cost / 100).toFixed(2),
            o.status,
          ]),
      );
      bind('details', (j) => details(shown[j]));
      bind('receive', (j) => receive(shown[j]));
    } else {
      const shown = events.filter(
        (e) =>
          match(e.sku, e.item.name, e.item.bin, e.po, e.memo, e.supplier) &&
          (!statusFilter || statusFilter === e.type) &&
          (!fromDate || e.date >= fromDate) &&
          (!toDate || e.date <= toDate),
      );
      metrics([
        ['history', 'Movements', shown.length],
        ['add', 'Units in', sum(shown, (e) => Math.max(0, e.qty))],
        ['orders', 'Units out', sum(shown, (e) => Math.max(0, -e.qty))],
        ['chart', 'Net change', signed(sum(shown, (e) => e.qty))],
      ]);
      table(
        shown,
        ['Item / Bin', 'Date', 'Type', 'Reference', 'Change', 'Balance'],
        (e) => [
          itemLabel(e.item),
          e.date,
          e.type,
          `${esc(e.po)}<small>${esc(e.memo || 'Opening count')}</small>`,
          `<b class="${e.qty < 0 ? 'bad' : 'accent'}">${signed(e.qty)}</b>`,
          e.balance,
        ],
        'stock-activity',
        ['SKU', 'Item', 'Bin', 'Date', 'Type', 'PO', 'Reference', 'Change', 'Balance'],
        (e) => [
          [e.sku, e.item.name, e.item.bin, e.date, e.type, e.po || '', e.memo || '', e.qty, e.balance],
        ],
      );
    }
  }
  list();
}
function lines(items, amount, max = () => 1000000) {
  return `<div class="lines">${items.map((i, k) => `<label><span>${itemLabel(i)}<small>${i.qty} in stock · ${money(i.cost)} each</small></span><input aria-label="${esc(i.sku)} units" type="number" step="1" min="0" max="${max(i)}" value="${amount(i)}" name="qty${k}" placeholder="—"></label>`).join('')}</div>`;
}
function summary(items, calc) {
  if (items.length > 5) {
    const container = form.querySelector('.lines');
    container.insertAdjacentHTML(
      'beforebegin',
      '<input id="lineSearch" aria-label="Find a line" type="search" placeholder="Find item, SKU or bin"><small id="lineMatches" role="status"></small>',
    );
    const rows = [...container.children];
    $('lineSearch').oninput = (e) => {
      const q = e.target.value.toLowerCase().trim();
      rows.forEach((row, i) => {
        const item = items[i];
        row.hidden = ![item.name, item.sku, item.bin].join(' ').toLowerCase().includes(q);
      });
      const count = rows.filter((row) => !row.hidden).length;
      $('lineMatches').textContent = q
        ? count + ' of ' + rows.length + ' shown. Totals include hidden lines.'
        : '';
      container.scrollTop = 0;
    };
    $('lineSearch').onkeydown = (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        const target = container.querySelector('label:not([hidden]) input');
        target?.focus();
        target?.select();
      }
    };
  }
  const update = () => {
    const values = getForm(form);
    $('summary').textContent = calc(items.map((i, k) => [i, values['qty' + k]]));
  };
  for (const input of form.querySelectorAll('.lines input')) input.oninput = update;
  update();
}
function purchase(all, orders, needed) {
  const items = [...needed, ...all.filter((i) => !needed.includes(i))];
  const suppliers = Array.from(new Set(orders.map((o) => o.supplier)));
  let n = 1001 + orders.length;
  while (orders.some((o) => o.po === 'PO-' + n)) n++;
  modal(
    'Purchase order',
    `
 <p>Record an order at standard cost. Nothing is sent to the supplier.</p>
 ${fields(['Supplier', `<input name="supplier" maxlength="60" required list="suppliers"><datalist id="suppliers">${choices(suppliers)}</datalist>`])}
 <div class="pair">${fields(['Order number', `<input name="po" value="PO-${n}" required maxlength="24">`], ['Delivery due', dateField(day(7))])}</div>
 <p>${needed.length ? 'Suggestions cover six weeks at the recent pace, counting incoming units. ' : ''}Leave unwanted lines blank.</p>
 ${lines(items, (i) => (needed.includes(i) ? i.suggest : ''))}
 <output id="summary"></output>`,
    'Record order',
    async (f) => {
      const po = f.po.trim().toUpperCase(),
        supplier = f.supplier.trim();
      if (!po || !supplier || po.length > 24) throw Error('Enter an order number and supplier.');
      if (orders.some((o) => o.po === po)) throw Error('That order number is already in use.');
      if (f.date < day(0)) throw Error('Select today or a later delivery date.');
      const rows = items
        .map((i, k) => ({
          sku: i.sku,
          po,
          supplier,
          due: f.date,
          kind: 'order',
          qty: 0,
          ordered: +f['qty' + k],
          memo: supplier,
        }))
        .filter((r) => r.ordered);
      if (!rows.length) throw Error('Enter a quantity for at least one item.');
      await append(rows);
      location.hash = 'orders';
      route();
      notice('Order recorded.');
    },
  );
  summary(
    items,
    (pairs) => sum(pairs, ([i, v]) => +v) + ' units · ' + money(sum(pairs, ([i, v]) => i.cost * v)),
  );
}
function countStock(items) {
  items = [...items].sort((a, b) => a.bin.localeCompare(b.bin));
  modal(
    'Cycle count',
    `
 <p>Enter the physical quantity in each bin. Leave unchecked bins blank.</p>
 ${lines(items, () => '')}
 <output id="summary"></output>
 ${fields(['Reference', '<input name="memo" required maxlength="80" value="Cycle count">'])}`,
    'Post counts',
    async (f) => {
      const rows = items.flatMap((i, k) => {
        const v = f['qty' + k];
        return v === ''
          ? []
          : [{ sku: i.sku, kind: 'count', count: +v, qty: +v - i.qty, memo: f.memo.trim() }];
      });
      if (!rows.length) throw Error('Count at least one item first.');
      await append(rows);
      notice('Counts posted.');
    },
  );
  summary(items, (pairs) => {
    const counted = pairs.filter(([, v]) => v !== '');
    return (
      counted.length +
      ' counted · ' +
      signed(sum(counted, ([i, v]) => v - i.qty)) +
      ' units · ' +
      money(sum(counted, ([i, v]) => (v - i.qty) * i.cost))
    );
  });
}
function details(o) {
  modal(
    o.po,
    `<p>${esc(o.supplier)} · Ordered ${o.date} · Due ${o.due}</p>
 ${o.lines.map((l) => `<div class="row"><div>${itemLabel(l.item)}</div><div>${l.received} / ${l.units} received<small>${money(l.units * l.item.cost)}</small></div></div>`).join('')}`,
    'Done',
    () => {},
    o.open ? '<button type="button" id="cancelOrder">Cancel outstanding units</button>' : '',
  );
  if (o.open) $('cancelOrder').onclick = () => receive(o, true);
}
function receive(o, cancel = false) {
  const pending = o.lines.filter((l) => l.open),
    items = pending.map((l) => l.item);
  const limit = (i) => pending.find((l) => l.item === i).open;
  modal(
    o.po + ' · ' + o.supplier,
    (cancel
      ? `<p>Cancel all ${o.open} outstanding units? Previous receipts stay in inventory.</p>`
      : `<p>Enter units received. Values start at the remaining order quantity. Set missing items to zero.</p>${lines(items, limit, limit)}<output id="summary"></output>`) +
      fields([
        cancel ? 'Reason' : 'Packing slip or reference',
        '<input required maxlength="80" name="memo">',
      ]),
    cancel ? 'Confirm cancellation' : 'Receive stock',
    async (f) => {
      const rows = items
        .map((i, k) => ({
          sku: i.sku,
          po: o.po,
          kind: cancel ? 'cancel' : 'receipt',
          qty: cancel ? 0 : +f['qty' + k],
          memo: f.memo.trim(),
        }))
        .filter((r) => cancel || r.qty);
      if (!rows.length) throw Error('Enter at least one unit to receive.');
      await append(rows);
      notice(cancel ? 'Remaining order canceled.' : 'Receipt posted.');
    },
  );
  if (!cancel)
    summary(items, (pairs) => sum(pairs, ([i, v]) => +v) + ' of ' + o.open + ' outstanding units');
}
function adjust(item, direction = 1, sku = '') {
  const amount =
    '<input type="number" required step="1" max="1000000" min="' + (item ? 1 : 0) + '" name="qty">';
  const body = item
    ? '<p>' +
      esc(item.sku) +
      ' · ' +
      item.qty +
      ' on hand in ' +
      esc(item.bin) +
      '</p>' +
      fields(
        [
          'Direction',
          '<select name="direction"><option value="1">Receive</option><option value="-1">Issue</option></select>',
        ],
        ['Units', amount],
        ['Reason or reference', '<input name="memo" required maxlength="80">'],
      )
    : fields(['Item name', '<input name="name" maxlength="60" required>']) +
      '<div class="pair">' +
      fields(
        ['SKU', '<input name="sku" required maxlength="24">'],
        ['Bin', '<input name="bin" maxlength="24" required>'],
        ['Opening quantity', amount],
        ['Reorder at', '<input type="number" min="0" max="1000000" name="min" required>'],
      ) +
      '</div>' +
      fields(['Unit cost (USD)', moneyField('cost', 0, 100000)]);
  modal(item ? item.name : 'New stock item', body, item ? 'Record movement' : 'Add item', async (f) => {
    const row = item
      ? { sku: item.sku, qty: Number(f.qty) * Number(f.direction), memo: f.memo.trim() }
      : {
          sku: f.sku.trim().toUpperCase(),
          bin: f.bin.trim(),
          name: f.name.trim(),
          qty: +f.qty,
          min: +f.min,
          cost: Math.round(Number(f.cost) * 100),
        };
    if (item && item.qty + row.qty < 0) throw Error('Only ' + item.qty + ' units are available.');
    if (item && !row.memo) throw Error('Add a reason or reference.');
    if (!item && (!row.name || !row.bin || !row.sku)) throw Error('Enter an item name, SKU and bin.');
    if (!item && state.doc.rows.some((r) => r.sku === row.sku)) throw Error('That SKU already exists.');
    await append([row]);
    if (!item) {
      filter = statusFilter = '';
      render();
    }
    notice('Stock updated.');
  });
  if (item) form.elements.direction.value = String(direction);
  else form.elements.sku.value = sku;
}

// Stock cards use a product symbol, with a generic package for custom SKUs.
const productShapes = {
  'LT-310': 'M6 21h9M10 21V9a6 6 0 0 1 10 0M16 9h7l-2 4h-3z',
  'LB-140': 'M4 10h16l-2 10H6zM8 10a4 4 0 0 1 8 0M7 14h10M8 17h8',
  'BK-020': 'M5 8h14l1 13H4zM9 11V6a3 3 0 0 1 6 0v5',
  'CR-045': 'M20 12a8 8 0 1 1-16 0 8 8 0 0 1 16 0M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0M20 12v8h2',
  'SC-008': 'M8 3h8l-2 4h-4zM10 7h4v11l-2 3-2-3zM9 11l6-2m-6 5 6-2m-6 5 6-2',
  'GL-015': 'M11 2h2v4h-2zM9 6h6l2 5v10H7V11zM7 14h10',
  'SB-130': 'M4 4h17v3H7v14H4zM7 16 16 7',
  'CB-820': 'M4 6h16v6l-3 4H7l-3-4zM8 9h8M12 16v5',
  'CH-065': 'M6 8h12v13H6zM9 3v5m6-5v5M13 11l-3 4h4l-3 4',
  'MS-100': 'M3 4h18v10H3zM12 14v4M4 21v-3h16v3',
  'HD-050': 'M5 13a7 7 0 0 1 14 0M4 13h3v5H4zM17 13h3v5h-3zM12 6v15m-4 0h8',
  'NB-501': 'M6 3h13v18H6zM4 7h4M4 12h4M4 17h4M12 8h.1M15 8h.1M12 12h.1M15 12h.1',
  'PF-210': 'M4 3h16v18H4zM8 7h8v10H8zM8 15l3-3 5 5',
  'PF-220': 'M4 4h16v3H4zM6 7v11h12V7M4 18h16v3H4z',
  'WC-300': 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M12 7v5l4 2',
  'PN-400': 'M3 5h18v14H3zM7 9h4v4H7zM14 8h4v3h-4zM14 14h3v2h-3z',
  'LT-200': 'M6 20h12m-6 0V11M4 11h16L16 4H8zM9 5l-2 6m10 0v4',
  'SB-112': 'M3 4h18v3H6v14H3zM6 18 17 7m-5 0-6 6',
  'CL-010': 'M7 10a5 5 0 1 1 10 0v6a5 5 0 1 1-10 0v-5m3 2v3a2 2 0 0 0 4 0V9a2 2 0 1 0-4 0',
  'LB-100': 'M4 8h16v12H4zM3 4h18v4H3zM9 12h6v3H9z',
  'TR-204': 'M3 7l3-3h12l3 3v10l-3 3H6l-3-3zM6 8h12v8H6z',
  'PL-205': 'M3 5h18v14H3zM6 8h12v8H6zM12 8v8',
  'CB-810': 'M4 5h6v5H4zM6 2v3m2-3v3m-1 5v5a5 5 0 0 0 10 0v-5m-2 0h4V6h-4zM17 3v3',
  'WH-701': 'M8 4h8v6H8zM12 10v6a4 4 0 0 0 8 0v-2M12 7v.1',
};
function productMark(item) {
  const path = Object.hasOwn(productShapes, item.sku) ? productShapes[item.sku] : workIcons.box;
  return `<span class="productMark swatch-${item.sku.charCodeAt(0) % 4}"><svg aria-hidden="true" class="glyph" viewBox="0 0 24 24"><path d="${path}"/></svg></span>`;
}
function product(i) {
  const { events, all, orders } = inventory();
  const recent = events.filter((r) => r.sku === i.sku);
  const history = balancesByDay(i);
  modal(
    i.name,
    `<div class="itemHead">${productMark(i)}<div><b>${esc(i.sku)} · Bin ${esc(i.bin)}</b><p>${money(i.cost)} per unit · ${money(i.qty * i.cost)} in stock</p></div></div>
 <div class="itemStats"><div>On hand<b>${i.qty}</b></div><div>Inbound<b>${i.inbound}</b></div><div>Reorder at<b>${i.min}</b></div><div>Lasts<b>${coverText(i)}</b></div></div>
 ${history.length > 1 ? `<div><h3>Stock level</h3><p>${i.daily ? `Using about ${(i.daily * 7).toFixed(1)} units a week.` : 'No recent issues.'}</p><div id="levels"></div></div>` : ''}
 ${i.suggest ? `<button id="buySku" type="button">Order ${i.suggest} units · ${money(i.suggest * i.cost)}</button>` : ''}
 <div class="row"><h3>Recent activity</h3><a href="#events?q=${esc(encodeURIComponent(i.sku))}" id="allMoves">Full history</a></div>
 <div class="movementLog">${recent
   .slice(0, 5)
   .map(
     (r) =>
       `<div><span>${esc(r.type)}<small>${short(r.date)} · ${esc(r.memo || r.po || 'Opening count')}</small></span><b>${signed(r.qty)}</b></div>`,
   )
   .join('')}</div>`,
    'Done',
    () => {},
    '<button type="button" id="moveOne">Move bin</button><button type="button" id="receiveOne">Receive stock</button><button type="button" id="issueOne">Issue stock</button>',
  );
  $('allMoves').onclick = () => dlg.close();
  if (history.length > 1)
    trendChart($('levels'), {
      points: history,
      label: i.name + ' units on hand by day',
      format: (n) => n.toLocaleString() + ' units',
      axis: (n) => n.toLocaleString(),
      rule: i.min ? { value: i.min, label: 'Reorder at ' + i.min } : null,
      height: 170,
    });
  $('moveOne').onclick = () => moveBin(i);
  $('receiveOne').onclick = () => adjust(i);
  $('issueOne').disabled = !i.qty;
  $('issueOne').onclick = () => adjust(i, -1);
  if ($('buySku')) $('buySku').onclick = () => purchase(all, orders, [i]);
}
const coverText = (i) =>
  !i.qty ? 'Out' : !Number.isFinite(i.cover) ? 'No recent use' : i.cover > 365 ? '1 year +' : i.cover === 1 ? '1 day' : i.cover + ' days';
function balancesByDay(i) {
  const daily = new Map(i.moves.filter((e) => e.date <= day(0)).map((e) => [e.date, { value: e.balance, note: e.type }]));
  const points = [...daily].map(([date, p]) => ({ date, ...p })).sort((a, b) => a.date.localeCompare(b.date));
  if (points.length && points.at(-1).date < day(0)) points.push({ date: day(0), value: i.qty });
  return points;
}
function sparkline(i) {
  const w = 96,
    h = 26,
    start = day(-70);
  let before = 0;
  const points = [];
  for (const p of balancesByDay(i))
    if (p.date <= start) before = p.value;
    else points.push(p);
  const top = Math.max(1, before, i.min, ...points.map((p) => p.value));
  const y = (n) => (h - 2 - (n / top) * (h - 4)).toFixed(1);
  const line = `M0 ${y(before)}` + points.map((p) => `H${((days(start, p.date) / 70) * w).toFixed(1)}V${y(p.value)}`).join('') + `H${w}`;
  return `<svg class="spark" width="${w}" height="${h}" role="img" aria-label="From ${before} to ${i.qty} units over ten weeks"><path class="min" d="M0 ${y(i.min)}H${w}"/><path d="${line}"/></svg>`;
}
// The floor map draws a rack for each aisle letter, with odd bins facing even ones.
let heat = 'level';
const binCode = (aisle, slot) => aisle + '-' + String(slot).padStart(2, '0');
function renderMap() {
  const { all, items } = inventory();
  const placed = new Map(),
    elsewhere = [];
  for (const i of all) {
    const at = /^([A-Z])-(\d{1,2})$/.exec(i.bin.toUpperCase());
    if (at && +at[2] >= 1 && +at[2] <= 24) {
      const code = binCode(at[1], +at[2]);
      placed.set(code, [...(placed.get(code) || []), i]);
    } else elsewhere.push(i);
  }
  const aisles = [...new Set(['A', 'B', 'C', 'D', ...[...placed.keys()].map((c) => c[0])])].sort();
  const slots = Math.max(12, ...[...placed.keys()].map((c) => +c.slice(2)));
  const busiest = Math.max(0.01, ...all.map((i) => i.daily));
  const status = (i) => (!i.qty ? 'out' : i.qty <= i.min ? 'low' : 'ok');
  const cell = (code) => {
    const here = placed.get(code) || [],
      i = here[0];
    if (!i) return `<div class="bin free" data-bin="${code}"><small>${code}</small></div>`;
    const fill = Math.min(1, i.qty / Math.max(1, i.min * 3));
    return `<button class="bin ${heat === 'level' ? status(i) : 'pick'}" data-bin="${code}" data-sku="${esc(i.sku)}" style="--fill:${fill.toFixed(2)};--heat:${(i.daily / busiest).toFixed(2)}" title="${esc(i.name)}">
 <small>${code}${here.length > 1 ? ' · +' + (here.length - 1) : ''}</small>${productMark(i)}<span>${esc(i.name)}</span>
 <b>${heat === 'level' ? (i.qty ? i.qty + ' units' : 'Out') : (i.daily * 7).toFixed(1) + ' / wk'}</b>${heat === 'level' ? '<i></i>' : ''}</button>`;
  };
  const low = all.filter((i) => status(i) === 'low').length,
    out = all.filter((i) => !i.qty).length;
  $('screen').innerHTML = `
 <div class="toolbar"><div><div class="eyebrow">Warehouse 01</div><h1>Floor map</h1></div>
 <div class="actions segments" role="group" aria-label="Color bins by"><button data-heat="level" aria-pressed="${heat === 'level'}">Stock level</button><button data-heat="pick" aria-pressed="${heat === 'pick'}">Pick activity</button></div></div>
 <section class="stats" id="stats"></section>
 <div class="row mapKey"><p>${matchMedia('(pointer:fine)').matches ? 'Drag an item to an empty bin to move it. ' : ''}Choose an item to see its history.</p><span class="grow"></span>
 ${heat === 'level' ? '<span class="binKey ok">In stock</span><span class="binKey low">Low</span><span class="binKey out">Out</span>' : '<span>Fewer picks</span><span class="ramp"></span><span>More picks</span>'}</div>
 <div class="floor">${aisles
   .map(
     (a) => `<section class="aisle" aria-label="Aisle ${a}"><h2>${a}</h2><div class="rack" style="--slots:${Math.ceil(slots / 2)}">
 ${[1, 2].map((side) => Array.from({ length: Math.ceil(slots / 2) }, (_, n) => cell(binCode(a, n * 2 + side))).join('')).join('')}</div></section>`,
   )
   .join('')}<div class="dock">${glyph('truck')}Packing and dispatch</div></div>
 ${elsewhere.length ? `<h2 class="other">Other locations</h2><div class="panel pad">${elsewhere.map((i) => `<button class="product" data-sku="${esc(i.sku)}">${productMark(i)}<span>${itemLabel(i)}</span></button>`).join('')}</div>` : ''}`;
  metrics([
    ['grid', 'Bins in use', placed.size + ' of ' + aisles.length * Math.ceil(slots / 2) * 2],
    ['box', 'Items in stock', all.length - out],
    ['warn', 'Low', low, low > 0],
    ['blocked', 'Out of stock', out, out > 0],
  ]);
  document.querySelectorAll('[data-heat]').forEach(
    (el) =>
      (el.onclick = () => {
        heat = el.dataset.heat;
        render();
        document.querySelector(`[data-heat="${heat}"]`).focus();
      }),
  );
  let moved = false;
  const floor = document.querySelector('.floor');
  $('screen').onclick = (e) => {
    const sku = e.target.closest('[data-sku]')?.dataset.sku;
    if (sku && !moved) product(items.get(sku));
    moved = false;
  };
  floor.onpointerdown = (e) => {
    const from = e.target.closest('[data-sku]');
    if (!from || e.button || e.pointerType === 'touch' || busy) return;
    const item = items.get(from.dataset.sku);
    let ghost, target;
    interacting = true;
    moved = false;
    const move = (event) => {
      if (!ghost) {
        if (Math.hypot(event.clientX - e.clientX, event.clientY - e.clientY) < 5) return;
        moved = true;
        ghost = from.cloneNode(true);
        ghost.classList.add('carried');
        ghost.style.width = from.offsetWidth + 'px';
        document.body.append(ghost);
        from.classList.add('lifting');
        floor.classList.add('moving');
      }
      ghost.style.left = event.clientX - from.offsetWidth / 2 + 'px';
      ghost.style.top = event.clientY - 30 + 'px';
      target?.classList.remove('target');
      target = document.elementFromPoint(event.clientX, event.clientY)?.closest('.bin.free');
      target?.classList.add('target');
    };
    const drop = async (event) => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', drop);
      removeEventListener('pointercancel', drop);
      ghost?.remove();
      from.classList.remove('lifting');
      floor.classList.remove('moving');
      target?.classList.remove('target');
      interacting = false;
      if (ghost) setTimeout(() => (moved = false));
      if (ghost && target && event.type === 'pointerup') await relocateItem(item, target.dataset.bin);
      resume();
    };
    addEventListener('pointermove', move);
    addEventListener('pointerup', drop);
    addEventListener('pointercancel', drop);
  };
}
async function relocateItem(item, bin, memo = 'Moved from ' + item.bin) {
  try {
    await append([{ sku: item.sku, kind: 'move', qty: 0, bin, memo }]);
    notice(item.name + ' moved to ' + bin + '.');
  } catch (e) {
    notice(e.message, true);
  }
}
function moveBin(i) {
  modal(
    'Move ' + i.name,
    `<p>Now in bin ${esc(i.bin)}. The move is added to its history.</p>` +
      fields(['New bin', '<input name="bin" maxlength="24" required placeholder="C-05" autocomplete="off">']),
    'Move item',
    async (f) => {
      const bin = f.bin.trim().toUpperCase();
      if (!bin || bin === i.bin.toUpperCase()) throw Error('Enter a different bin.');
      await append([{ sku: i.sku, kind: 'move', qty: 0, bin, memo: 'Moved from ' + i.bin }]);
      notice(i.name + ' moved to ' + bin + '.');
    },
  );
}
findRecords = () => {
  const { all, orders } = inventory();
  return [
    ...all.map((i) => ({
      label: i.name,
      icon: 'box',
      note: `${i.sku} · Bin ${i.bin} · ${i.qty} in stock`,
      run: () => product(i),
    })),
    ...orders.map((o) => ({
      label: o.po,
      icon: 'orders',
      note: o.supplier + ' · ' + o.status,
      run: () => details(o),
    })),
  ];
};
quickActions = () => {
  const { all, orders } = inventory();
  return [
    { label: 'New item', icon: 'add', run: () => adjust() },
    { label: 'New purchase order', icon: 'orders', run: () => purchase(all, orders, []) },
    { label: 'Cycle count', icon: 'checklist', run: () => countStock(all) },
  ];
};

start();
