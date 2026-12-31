const seed = () => ({
  rows: [
    ['LT-200', 'Brass desk lamp', 'A-04', 17, 6, 5200],
    ['CL-010', 'Cable clip set', 'B-16', 8, 12, 435],
    ['SB-112', 'Birch shelf bracket', 'B-07', 39, 12, 1495],
    ['LB-100', 'Linen storage bin', 'A-02', 4, 6, 1750],
    ['TR-204', 'Oak desk tray', 'D-10', 21, 8, 1920],
    ['PL-205', 'Felt desk mat', 'C-14', 12, 4, 2600],
    ['CB-810', 'USB-C cable', 'C-01', 0, 20, 630],
    ['WH-701', 'Steel wall hook', 'D-03', 46, 15, 550],
  ].map(([sku, name, bin, qty, min, cost], i) => ({
    date: day(-16 + i),
    id: id(),
    sku,
    name,
    bin,
    qty,
    min,
    cost,
  })),
});
let filter = '',
  low = false;
function render() {
  const items = new Map();
  for (const row of state.doc.rows) {
    if (row.name) items.set(row.sku, { ...row });
    else items.get(row.sku).qty += row.qty;
  }
  const all = [...items.values()];
  $('screen').innerHTML =
    '<div class="toolbar"><div><div class="eyebrow">Warehouse 01 · Inventory</div><h1>Stock on hand</h1><p>Receive and issue items by SKU and bin.</p></div><div class="actions"><button id="export">Export CSV</button><button class="primary" id="add">+ New item</button></div></div><section id="stats" class="stats"></section>' +
    '<div class="filters"><input type="search" id="query" aria-label="Search stock" placeholder="Find item, SKU or bin"><div class="tabs"><button id="all" aria-pressed="' +
    !low +
    '">All stock</button><button id="low" aria-pressed="' +
    low +
    '">Reorder</button></div></div><section class="panel scroll" id="stock"></section>';
  stats([
    ['Stock value', money(all.reduce((s, i) => s + i.qty * i.cost, 0))],
    ['Units', all.reduce((s, i) => s + i.qty, 0).toLocaleString()],
    ['SKUs', all.length],
    ['Reorder', all.filter((i) => i.qty <= i.min).length, true],
  ]);
  $('query').value = filter;
  function list() {
    const shown = all.filter(
      (i) =>
        (!low || i.qty <= i.min) &&
        [i.name, i.sku, i.bin].join(' ').toLowerCase().includes(filter.toLowerCase()),
    );
    $('stock').innerHTML = shown.length
      ? '<table><thead><tr><th>Item / SKU</th><th>Bin</th><th>On hand</th><th>Reorder at</th><th>Unit cost</th><th>Value</th><th>Actions</th></tr></thead><tbody>' +
        shown
          .map(
            (i) =>
              '<tr><td><b>' +
              esc(i.name) +
              '</b><small>' +
              esc(i.sku) +
              '</small></td><td>' +
              esc(i.bin) +
              '</td><td><span class="tag ' +
              (i.qty <= i.min ? 'warn' : '') +
              '">' +
              i.qty +
              (i.qty === 0 ? ' · Out' : i.qty <= i.min ? ' · Low' : '') +
              '</span></td><td>' +
              i.min +
              '</td><td>' +
              money(i.cost) +
              '</td><td>' +
              money(i.cost * i.qty) +
              '</td><td><div class="actions" style="justify-content:end;flex-wrap:nowrap"><button data-move="' +
              esc(i.sku) +
              '">Adjust</button><button data-history="' +
              esc(i.sku) +
              '">History</button></div></td></tr>',
          )
          .join('') +
        '</tbody></table>'
      : '<p class="empty">No items match these filters.</p>';
    document
      .querySelectorAll('[data-move]')
      .forEach((el) => (el.onclick = () => adjust(items.get(el.dataset.move))));
    document.querySelectorAll('[data-history]').forEach(
      (el) =>
        (el.onclick = () => {
          const sku = el.dataset.history;
          modal(
            items.get(sku).name,
            state.doc.rows
              .filter((r) => r.sku === sku)
              .reverse()
              .map(
                (r) =>
                  '<div class="row"><div>' +
                  esc(r.memo || 'Opening count') +
                  '<small style="display:block">' +
                  r.date +
                  '</small></div><strong>' +
                  (r.qty > 0 ? '+' : '') +
                  r.qty +
                  '</strong></div>',
              )
              .join(''),
            'Done',
            () => {},
          );
        }),
    );
    $('export').onclick = () =>
      download('inventory', [
        ['SKU', 'Item', 'Bin', 'Quantity', 'Reorder at', 'Unit cost USD'],
        ...shown.map((i) => [i.sku, i.name, i.bin, i.qty, i.min, (i.cost / 100).toFixed(2)]),
      ]);
  }
  $('query').oninput = (e) => {
    filter = e.target.value;
    list();
  };
  $('all').onclick = () => {
    low = false;
    render();
  };
  $('low').onclick = () => {
    low = true;
    render();
  };
  $('add').onclick = () => adjust();
  list();
}
function adjust(item) {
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
    if (!item && state.doc.rows.some((r) => r.sku === row.sku)) throw Error('That SKU already exists.');
    await save({ rows: [...state.doc.rows, { ...row, id: id(), date: day(0) }] });
    filter = '';
    low = false;
    render();
    notice('Stock updated.');
  });
}
start();
