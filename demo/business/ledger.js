const accounts = ['Cash', 'Receivables', 'Equipment', 'Payables', 'Equity', 'Sales', 'Supplies', 'Rent'];
const seed = () => ({
  rows: [
    [-26, 'Owner contribution', 0, 4, 1800000],
    [-24, 'Workshop lease', 7, 0, 210000],
    [-20, 'Equipment on credit', 2, 3, 328000],
    [-18, 'Retail receipts', 0, 5, 468000],
    [-13, 'Packing supplies', 6, 0, 53500],
    [-7, 'Design invoice', 1, 5, 182000],
    [-3, 'Supplier payment', 3, 0, 100000],
    [-1, 'Customer deposit on invoice', 0, 1, 90000],
  ].map(([d, memo, debit, credit, amount]) => ({ date: day(d), memo, debit, credit, amount, id: id() })),
});
let view = 'Journal',
  account = '';
const choices = (n) =>
  accounts
    .map(
      (label, i) =>
        '<option value="' + i + '" ' + (i === n ? 'selected' : '') + '>' + label + '</option>',
    )
    .join('');
function render() {
  const rows = state.doc.rows,
    balance = accounts.map(() => 0),
    reversed = new Set();
  rows.forEach((r) => {
    balance[r.debit] += r.amount;
    balance[r.credit] -= r.amount;
    if (r.reverse) reversed.add(r.reverse);
  });
  const income = -balance[5],
    expenses = balance[6] + balance[7];
  const list = rows
    .filter((r) => account === '' || r.debit === +account || r.credit === +account)
    .reverse()
    .sort((a, b) => b.date.localeCompare(a.date));
  const journal =
    '<tr><th>Date</th><th style="text-align:left">Description</th><th>Debit</th><th>Credit</th><th>Amount</th><th></th></tr></thead><tbody>' +
    list
      .map(
        (r) =>
          '<tr><td>' +
          short(r.date) +
          ', ' +
          r.date.slice(0, 4) +
          '</td><td style="text-align:left">' +
          esc(r.memo) +
          '</td><td>' +
          accounts[r.debit] +
          '</td><td>' +
          accounts[r.credit] +
          '</td><td><b>' +
          money(r.amount) +
          '</b></td><td>' +
          (r.reverse
            ? '<small>Reversal</small>'
            : reversed.has(r.id)
              ? '<small>Reversed</small>'
              : '<button data-id="' + esc(r.id) + '">Reverse</button>') +
          '</td></tr>',
      )
      .join('');
  const trial =
    '<tr><th>Account</th><th>Debit</th><th>Credit</th></tr></thead><tbody>' +
    accounts
      .map(
        (a, i) =>
          '<tr><td>' +
          a +
          '</td><td>' +
          money(Math.max(0, balance[i])) +
          '</td><td>' +
          money(Math.max(0, -balance[i])) +
          '</td></tr>',
      )
      .join('') +
    '</tbody><tfoot><tr><td>Totals</td>' +
    [1, -1]
      .map((k) => '<td>' + money(balance.reduce((s, n) => s + Math.max(0, n * k), 0)) + '</td>')
      .join('') +
    '</tr></tfoot>';
  const report =
    '<tr><th>Profit and loss</th><th>All dates</th></tr></thead><tbody>' +
    [
      ['Sales', income],
      ['Supplies', -balance[6]],
      ['Rent', -balance[7]],
      ['Net income', income - expenses],
    ]
      .map(([k, v]) => '<tr><td>' + k + '</td><td><strong>' + money(v) + '</strong></td></tr>')
      .join('');
  $('screen').innerHTML =
    '<div class="toolbar"><div><div class="eyebrow">Accounting · USD</div><h1>General ledger</h1><p>Double-entry books for a small workshop</p></div><div class="actions"><button id="export">Export CSV</button><button class="primary" id="add">+ New entry</button></div></div><section id="stats" class="stats"></section>' +
    '<div class="filters"><div class="tabs">' +
    ['Journal', 'Trial balance', 'Profit & loss']
      .map((v) => '<button data-tab="' + v + '" aria-pressed="' + (view === v) + '">' + v + '</button>')
      .join('') +
    '</div><span class="grow"></span>' +
    (view === 'Journal'
      ? '<select aria-label="Account" id="filter"><option value="">All accounts</option>' +
        choices(+account) +
        '</select>'
      : '') +
    '</div>' +
    '<section class="panel scroll"><table><thead>' +
    (view === 'Journal' ? journal : view === 'Trial balance' ? trial : report) +
    '</table></section>';
  stats([
    ['Cash balance', money(balance[0])],
    ['Receivables', money(balance[1])],
    ['Payables', money(-balance[3])],
    ['Net income', money(income - expenses), income < expenses],
  ]);
  if ($('filter')) {
    $('filter').value = account;
    $('filter').onchange = (e) => {
      account = e.target.value;
      render();
    };
  }
  $('add').onclick = () => entry();
  $('export').onclick = () =>
    download('journal', [
      ['Date', 'Description', 'Debit', 'Credit', 'USD'],
      ...rows.map((r) => [
        r.date,
        r.memo,
        accounts[r.debit],
        accounts[r.credit],
        (r.amount / 100).toFixed(2),
      ]),
    ]);
  document.querySelectorAll('[data-tab]').forEach(
    (el) =>
      (el.onclick = () => {
        view = el.dataset.tab;
        render();
      }),
  );
  document
    .querySelectorAll('[data-id]')
    .forEach((el) => (el.onclick = () => entry(rows.find((r) => r.id === el.dataset.id))));
}
function entry(old) {
  const details = old
    ? '<p>Reverse ' +
      esc(old.memo) +
      ' for ' +
      money(old.amount) +
      ' by debiting ' +
      accounts[old.credit] +
      ' and crediting ' +
      accounts[old.debit] +
      '. The original entry stays in the journal.</p>'
    : fields(
        ['Description', '<input name="memo" required maxlength="90" placeholder="Workshop sales">'],
        ['Amount (USD)', moneyField()],
      ) +
      '<div class="pair">' +
      fields(
        ['Debit', '<select name="debit">' + choices(0) + '</select>'],
        ['Credit', '<select name="credit">' + choices(5) + '</select>'],
      ) +
      '</div>';
  modal(
    old ? 'Reverse entry' : 'New entry',
    fields(['Date', dateField()]) + details,
    old ? 'Post reversal' : 'Post entry',
    async (f) => {
      if (!old && f.debit === f.credit) throw Error('Select two different accounts.');
      const row = old
        ? {
            reverse: old.id,
            memo: ('Reversal · ' + old.memo).slice(0, 90),
            amount: old.amount,
            debit: old.credit,
            credit: old.debit,
          }
        : {
            memo: f.memo.trim(),
            amount: Math.round(Number(f.amount) * 100),
            debit: +f.debit,
            credit: +f.credit,
          };
      await save({ rows: [...state.doc.rows, { ...row, date: f.date, id: id() }] });
      view = 'Journal';
      account = '';
      render();
      notice('Entry posted.');
    },
  );
}
start();
