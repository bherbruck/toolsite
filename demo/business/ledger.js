// Account numbers are saved in entries. Add new ones at the end.
const accounts = [
  'Cash',
  'Receivables',
  'Equipment',
  'Payables',
  'Equity',
  'Sales',
  'Supplies',
  'Rent',
  'Payroll',
  'Software',
  'Marketing',
  'Utilities',
];
const expenses = [8, 7, 6, 10, 11, 9];
const spent = (b) => expenses.reduce((n, i) => n + b[i], 0);
const pnl = (b) => -b[5] - spent(b);
const choices = (n) =>
  accounts
    .map(
      (label, i) =>
        '<option value="' + i + '" ' + (i === n ? 'selected' : '') + '>' + label + '</option>',
    )
    .join('');
const pages = {
  overview: 'Overview',
  invoices: 'Invoices',
  customers: 'Customers',
  journal: 'Journal',
  reconcile: 'Reconcile',
  trial: 'Trial balance',
  profit: 'Profit & loss',
  balance: 'Balance sheet',
};
const cents = (v) => Math.round(Number(v) * 100);
const total = (items) => items.reduce((s, i) => s + i.quantity * i.price, 0);
const number = (n) => 'INV-' + String(n).padStart(4, '0');
const dateLabel = (s) => short(s) + ', ' + s.slice(0, 4);
const issue = (invoice, date) => ({
  id: id(),
  date,
  invoice,
  amount: total(invoice.items),
  debit: 1,
  credit: 5,
  memo: (number(invoice.number) + ' · ' + invoice.customer).slice(0, 90),
});
// Months count back from this one: on(-1, 28) is the 28th of last month.
function on(month, date) {
  const now = new Date(day(0) + 'T12:00:00Z');
  const last = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + month + 1, 0)).getUTCDate();
  return new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + month, Math.min(date, last)))
    .toISOString()
    .slice(0, 10);
}
function seed() {
  const seller = 'Maple Works',
    start = on(-5, 1),
    entries = [];
  const post = (date, memo, debit, credit, dollars, extra) =>
    entries.push({ id: id(), date, memo, debit, credit, amount: Math.round(dollars * 100), ...extra });
  post(start, 'Owner contribution', 0, 4, 18000);
  post(on(-5, 2), 'Table saw and dust extraction', 2, 3, 6400);
  post(on(-4, 20), 'Equipment supplier · first installment', 3, 0, 2400);
  post(on(-2, 20), 'Equipment supplier · second installment', 3, 0, 2400);
  for (let m = -5, i = 0; m <= 0; m++, i++) {
    post(on(m, 1), 'Workshop rent', 7, 0, 2100);
    post(on(m, 3), 'Design software', 9, 0, 189);
    post(on(m, 6), 'Timber and hardware', 6, 0, [940, 1120, 860, 1385, 1010, 1240][i]);
    post(on(m, 12), 'Electricity and heating', 11, 0, [212, 205, 238, 267, 301, 318][i]);
    post(on(m, 14), 'Showroom sales', 0, 5, [2710, 2940, 2480, 3350, 3620, 3890][i]);
    post(on(m, 18), ['Photo shoot', 'Local paper advert', 'Craft fair stand', 'Search ads', 'Search ads', 'Holiday mailer'][i], 10, 0, [380, 240, 720, 310, 310, 465][i]);
    post(on(m, 27), 'Showroom sales', 0, 5, [2380, 3120, 2890, 3040, 3980, 4210][i]);
    post(on(m, 28), 'Payroll', 8, 0, i < 3 ? 4600 : 5350);
  }
  // Days ago, payment terms, customer, item, quantity, price, days until paid, part paid.
  [
    [168, 30, 'Greenbank Studio', 'Design work', 14, 135, 26],
    [157, 30, 'Copper Press', 'Display stands', 10, 56, 31],
    [149, 14, 'Fairview Books', 'Oak shelf', 9, 80, 12],
    [138, 30, 'Harbor Yoga', 'Studio bench', 6, 220, 35],
    [126, 30, 'Greenbank Studio', 'Reception desk', 1, 2850, 28],
    [117, 30, 'Tidewater Cafe', 'Café table', 8, 310, 33],
    [104, 14, 'Juniper Dental', 'Waiting room seating', 5, 460, 15],
    [95, 30, 'Northside School', 'Student workbench', 12, 195, 41],
    [83, 30, 'Fairview Books', 'Display case', 3, 740, 24],
    [74, 30, 'Copper Press', 'Type cabinet', 2, 1280, 30],
    [62, 30, 'Harbor Yoga', 'Wall shelving', 10, 165, 29],
    [55, 30, 'Tidewater Cafe', 'Service counter', 1, 3940, 31, 2000],
    [44, 30, 'Greenbank Studio', 'Design work', 22, 135, 27],
    [41, 7, 'Olive & Finch', 'Turned lamp base', 15, 42],
    [31, 30, 'Northside School', 'Library shelving', 14, 185],
    [22, 14, 'Juniper Dental', 'Side table', 6, 210],
    [16, 30, 'Fairview Books', 'Window display', 1, 1680],
    [9, 14, 'Copper Press', 'Workshop stool', 12, 98],
    [4, 30, 'Harbor Yoga', 'Mat rack', 4, 275],
  ]
    .filter(([ago]) => day(-ago) >= start)
    .forEach(([ago, terms, customer, name, quantity, price, paid, part], i) => {
      const bill = issue(
        { seller, customer, number: 1001 + i, due: day(terms - ago), items: [{ name, quantity, price: price * 100 }] },
        day(-ago),
      );
      entries.push(bill);
      if (paid)
        post(day(paid - ago), `${number(1001 + i)} · ${part ? 'Partial payment' : 'Bank transfer'}`, 0, 1, part || bill.amount / 100, { payment: bill.id });
    });
  const rows = entries.filter((r) => r.date <= day(0)).sort((a, b) => a.date.localeCompare(b.date));
  // Two months are already reconciled, which leaves last month to close.
  let balance = 0,
    after = '';
  const statements = [on(-3, 31), on(-2, 31)].map((date) => {
    const cash = rows.filter((r) => (r.debit === 0 || r.credit === 0) && r.date <= date && r.date > after);
    balance = cash.reduce((n, r) => n + (r.debit === 0 ? r.amount : -r.amount), balance);
    after = date;
    return { date, balance, ids: cash.map((r) => r.id) };
  });
  return { rows: { put: rows }, statements };
}
function ledger(rows) {
  const bills = new Map(),
    byID = new Map(),
    reversed = new Set();
  for (const r of rows) {
    byID.set(r.id, r);
    const original = r.reverse ? byID.get(r.reverse) : r;
    if (r.reverse) reversed.add(r.reverse);
    if (r.invoice) bills.set(r.id, { ...r, paid: 0, payments: [] });
    const bill = bills.get(original.payment || original.id);
    if (!bill) continue;
    bill.last = r.date;
    if (original.payment) {
      bill.payments.push(r);
      bill.paid += (r.reverse ? -1 : 1) * r.amount;
    } else if (r.reverse) bill.void = true;
    bill.open = bill.void ? 0 : bill.amount - bill.paid;
    bill.status = bill.void
      ? 'Void'
      : !bill.open
        ? 'Paid'
        : bill.invoice.due < day(0)
          ? 'Overdue'
          : bill.paid
            ? 'Partial'
            : 'Unpaid';
  }
  return { bills, byID, reversed };
}
function balances(rows) {
  const b = accounts.map(() => 0);
  for (const r of rows) {
    b[r.debit] += r.amount;
    b[r.credit] -= r.amount;
  }
  return b;
}
let nextCustomer = '',
  account = '',
  statusFilter = 'All invoices',
  search = '',
  from = '',
  to = '';
addEventListener('hashchange', () => {
  dlg.close();
  search = nextCustomer;
  nextCustomer = '';
  statusFilter = 'All invoices';
  if (state?.doc) render();
});
const route = () => (Object.hasOwn(pages, location.hash.slice(1)) ? location.hash.slice(1) : 'overview');
function render() {
  const rows = state.doc.rows,
    view = route();
  workspaceNav(Object.entries(pages), view);
  if (view === 'overview') return overview(rows);
  if (view === 'reconcile') return reconcile(rows);
  const { bills, reversed, byID } = ledger(rows);
  const all = [...bills.values()];
  const period = rows.filter((r) => (!to || r.date <= to) && (!from || r.date >= from));
  const closing = balances(rows.filter((r) => !to || r.date <= to)),
    activity = balances(period);
  const invoices = view === 'invoices',
    journal = view === 'journal',
    sales = invoices || view === 'customers',
    asOf = view === 'balance' || view === 'trial';
  $('screen').innerHTML = `
 <div class="toolbar"><div><h1>${pages[view]}</h1></div>
 <div class="actions"><button id="export" aria-label="Export CSV" title="Export CSV">${glyph('download')}<span>Export CSV</span></button><button class="${sales ? '' : 'primary'}" id="add">+ New entry</button>${sales ? '<button class="primary" id="issue">+ New invoice</button>' : ''}</div></div>
 <section class="stats" id="stats"></section>
 <div class="filters">
 ${sales || journal ? findField('search', journal ? 'Search descriptions' : 'Customer or invoice #', search) : ''}
 ${
   sales
     ? invoices
       ? `<select id="status" aria-label="Status">${['All invoices', 'Outstanding', 'Overdue', 'Next 7 days', 'Later', 'Paid', 'Void'].map((v) => '<option ' + (statusFilter === v ? 'selected' : '') + '>' + v + '</option>').join('')}</select>`
       : ''
     : `${journal ? `<select aria-label="Account" id="filter"><option value="">All accounts</option>${choices(account === '' ? -1 : +account)}</select>` : ''}
 ${asOf ? '' : `<label>From ${dateField(from)}</label>`}<label>${asOf ? 'As of' : 'To'} ${dateField(to)}</label>
 <button id="month">${asOf ? 'Today' : 'This month'}</button><button id="clear">All dates</button>`
 }
 <span class="grow"></span><small id="count"></small></div>
 <section class="panel" id="results"></section>`;
  if (sales) {
    const sum = (f) => all.reduce((s, r) => s + (f(r) ? r.open : 0), 0);
    const overdue = sum((r) => r.status === 'Overdue');
    metrics([
      ['invoice', 'Outstanding', money(sum(() => true))],
      ['clock', 'Overdue invoices', all.filter((r) => r.status === 'Overdue').length, !!overdue],
      [
        'people',
        'Customers owing',
        new Set(all.filter((r) => r.open).map((r) => r.invoice.customer)).size,
      ],
      ['done', 'Collected', money(all.reduce((s, r) => s + r.paid, 0))],
    ]);
    $('issue').onclick = () => newInvoice(all);
    if (invoices) {
      const buckets = ['Overdue', 'Next 7 days', 'Later'];
      const outstanding = sum(() => true);
      if (outstanding) {
        const parts = buckets.map((label) => ({ label, amount: sum((r) => bucket(r) === label) }));
        $('stats').insertAdjacentHTML(
          'afterend',
          `<section class="collection" aria-label="Expected collections"><div><h2>Balance by due date</h2>
          <div class="ageBar">${parts.map(({ amount }, index) => `<i class="age${index}" style="width:${(amount / outstanding) * 100}%"></i>`).join('')}</div></div>
          ${parts.map(({ label, amount }, index) => `<button data-age="${label}" aria-pressed="${statusFilter === label}"><i class="age${index}"></i>${label}<strong>${money(amount)}</strong></button>`).join('')}
        </section>`,
        );
        for (const btn of document.querySelectorAll('[data-age]'))
          btn.onclick = () => {
            statusFilter = statusFilter === btn.dataset.age ? 'All invoices' : btn.dataset.age;
            search = '';
            render();
          };
      }
    }
  } else {
    metrics([
      ['wallet', 'Cash balance', money(closing[0])],
      ['invoice', 'Receivables', money(closing[1])],
      ['orders', 'Payables', money(-closing[3] || 0)],
      [
        'chart',
        asOf ? 'Net income to date' : 'Period net income',
        money(pnl(asOf ? closing : activity) || 0),
        pnl(asOf ? closing : activity) < 0,
      ],
    ]);
    const dates = [...document.querySelectorAll('.filters input[type=date]')];
    for (const input of dates) input.required = false;
    const end = dates.at(-1),
      start = asOf ? null : dates[0];
    if (start) {
      if (to) start.max = to;
      if (from) end.min = from;
      start.onchange = () => {
        if (!start.value || start.reportValidity()) {
          from = start.value;
          render();
        }
      };
    }
    end.onchange = () => {
      if (!end.value || end.reportValidity()) {
        to = end.value;
        if (asOf && from > to) from = '';
        render();
      }
    };
    $('clear').onclick = () => {
      from = to = '';
      render();
    };
    $('month').onclick = () => {
      to = day(0);
      from = asOf ? '' : to.slice(0, 8) + '01';
      render();
    };
  }
  $('add').onclick = () => entry();
  const getters = invoices
    ? [
        (r) => r.invoice.number,
        (r) => r.invoice.customer,
        (r) => r.invoice.due,
        (r) => r.status,
        (r) => r.amount,
        (r) => r.open,
      ]
    : journal
      ? [
          (r) => r.date,
          (r) => r.memo,
          (r) => accounts[r.debit],
          (r) => accounts[r.credit],
          (r) => r.amount,
        ]
      : view === 'customers'
        ? [(r) => r[0], (r) => r[1][0], (r) => r[1][1], (r) => r[1][2], (r) => r[1][3]]
        : [];
  function table(headers, body, exportRows) {
    $('results').innerHTML =
      `<div class="scroll"><table class="${view}"><thead><tr>${headers.map((h) => '<th>' + h + '</th>').join('')}</tr></thead><tbody>${body}</tbody></table></div>` +
      (body ? '' : '<div class="empty">No matches. Try another filter or add a record.</div>');
    orderHead(view, $('results'), getters, list);
    $('export').onclick = () => download(view, exportRows);
    $('export').disabled = !body;
  }

  function list() {
    const match = (s) => s.toLowerCase().includes(search.trim().toLowerCase());
    if (sales) {
      const shown = all
        .filter(
          (r) =>
            (statusFilter === 'All invoices' ||
              statusFilter === r.status ||
              statusFilter === bucket(r) ||
              (statusFilter === 'Outstanding' && r.open)) &&
            match(number(r.invoice.number) + ' ' + r.invoice.customer),
        )
        .sort((a, b) => Number(!a.open) - Number(!b.open) || a.invoice.due.localeCompare(b.invoice.due));
      $('count').textContent = shown.length + ' of ' + all.length + ' invoices';
      if (invoices) {
        orderRows(view, shown, getters);
        table(
          ['Invoice', 'Customer', 'Due', 'Status', 'Total', 'Balance', ''],
          shown
            .map(
              (r) => `
 <tr><td><button class="link" data-bill="${esc(r.id)}">${number(r.invoice.number)}</button><small>${dateLabel(r.date)}</small></td>
 <td><span class="customer">${monogram(r.invoice.customer)}${esc(r.invoice.customer)}</span></td><td data-due>${dateLabel(r.invoice.due)}${r.status === 'Overdue' ? `<small class="bad">${Math.round((Date.parse(day(0)) - Date.parse(r.invoice.due)) / 86400000)}d late</small>` : ''}</td>
 <td><span class="tag ${r.status}">${r.status}</span></td><td>${money(r.amount)}</td>
 <td><b>${money(r.open)}</b></td><td>${r.open ? `<button data-pay="${esc(r.id)}">Record payment</button>` : `<button data-bill="${esc(r.id)}">View</button>`}</td></tr>`,
            )
            .join(''),
          [
            ['Number', 'Customer', 'Issued', 'Due', 'Status', 'Total USD', 'Paid USD', 'Balance USD'],
            ...shown.map((r) => [
              number(r.invoice.number),
              r.invoice.customer,
              r.date,
              r.invoice.due,
              r.status,
              r.amount / 100,
              r.paid / 100,
              r.open / 100,
            ]),
          ],
        );
        paymentButtons(bills);
        document
          .querySelectorAll('[data-bill]')
          .forEach((el) => (el.onclick = () => detail(bills.get(el.dataset.bill), reversed)));
      } else {
        const groups = new Map();
        for (const r of shown) {
          const k = r.invoice.customer;
          const sums = groups.get(k) || [0, 0, 0, 0];
          const days = (Date.parse(day(0)) - Date.parse(r.invoice.due)) / 86400000;
          sums[days <= 0 ? 0 : days <= 30 ? 1 : 2] += r.open;
          sums[3] += r.open;
          groups.set(k, sums);
        }
        const clients = [...groups.entries()].sort((a, b) => b[1][3] - a[1][3]);
        orderRows(view, clients, getters);
        const headers = ['Customer', 'Current', '1–30 days late', '31+ days late', 'Outstanding'];
        table(
          headers,
          clients
            .map(
              ([name, sums]) =>
                `<tr><td><button class="link" data-client="${esc(name)}">${monogram(name)}${esc(name)}</button></td>${sums.map((v) => '<td>' + money(v) + '</td>').join('')}</tr>`,
            )
            .join(''),
          [headers, ...clients.map(([name, sums]) => [name, ...sums.map((v) => v / 100)])],
        );
        document.querySelectorAll('[data-client]').forEach(
          (el) =>
            (el.onclick = () => {
              nextCustomer = el.dataset.client;
              location.hash = 'invoices';
            }),
        );
      }
    } else if (journal) {
      const shown = period
        .filter(
          (r) => (account === '' || r.debit === +account || r.credit === +account) && match(r.memo),
        )
        .reverse()
        .sort((a, b) => b.date.localeCompare(a.date));
      $('count').textContent = shown.length + ' of ' + rows.length + ' entries';
      orderRows(view, shown, getters);
      const label = (r) => (r.reverse ? 'Reversal' : reversed.has(r.id) ? 'Reversed' : '');
      table(
        ['Date', 'Description', 'Debit', 'Credit', 'Amount', ''],
        shown
          .map(
            (r) => `
 <tr><td>${dateLabel(r.date)}</td><td>${esc(r.memo)}</td><td>${accounts[r.debit]}</td><td>${accounts[r.credit]}</td>
 <td><b>${money(r.amount)}</b></td><td>${label(r) || `<button data-id="${esc(r.id)}">Reverse</button>`}</td></tr>`,
          )
          .join(''),
        [
          ['Date', 'Description', 'Debit', 'Credit', 'USD', 'Status', 'ID', 'Reverses', 'Invoice ID'],
          ...shown.map((r) => [
            r.date,
            r.memo,
            accounts[r.debit],
            accounts[r.credit],
            r.amount / 100,
            label(r),
            r.id,
            r.reverse || '',
            r.payment || (r.invoice ? r.id : ''),
          ]),
        ],
      );
      document.querySelectorAll('[data-id]').forEach(
        (el) =>
          (el.onclick = () => {
            const row = byID.get(el.dataset.id);
            entry(row, bills.get(row.payment || row.id));
          }),
      );
    }
  }
  if (sales || journal) {
    $('search').oninput = (e) => {
      search = e.target.value;
      list();
    };
    if (invoices)
      $('status').onchange = (e) => {
        statusFilter = e.target.value;
        document
          .querySelectorAll('[data-age]')
          .forEach((el) => el.setAttribute('aria-pressed', el.dataset.age === statusFilter));
        list();
      };
    if (journal)
      $('filter').onchange = (e) => {
        account = e.target.value;
        list();
      };
    list();
  } else {
    const b = closing;
    const trial = view === 'trial';
    // Show each month beside the total when they fit.
    const list = [...new Set(period.map((r) => r.date.slice(0, 7)))].sort();
    const split = !asOf && list.length > 1 && list.length <= 12;
    const periods = [
      ...(split ? list.map((m) => balances(period.filter((r) => r.date.startsWith(m)))) : []),
      activity,
    ];
    const columns = trial
      ? ['Account', 'Debit', 'Credit']
      : asOf
        ? [pages[view], 'USD']
        : [pages[view], ...(split ? list.map(monthLabel) : []), 'Total USD'];
    const sums = (k) => b.reduce((s, n) => s + Math.max(0, n * k), 0);
    const report = trial
      ? [
          ...accounts.map((a, i) => [a, Math.max(0, b[i]), Math.max(0, -b[i])]),
          ['Total', sums(1), sums(-1)],
        ]
      : asOf
        ? [
            ['Cash', b[0]],
            ['Receivables', b[1]],
            ['Equipment', b[2]],
            ['Total assets', b[0] + b[1] + b[2]],
            ['Payables', -b[3]],
            ['Equity', -b[4]],
            ['Accumulated income', pnl(b)],
            ['Total liabilities and equity', -b[3] - b[4] + pnl(b)],
          ]
        : [
            ['Sales', ...periods.map((b) => -b[5])],
            ...expenses.map((n) => [accounts[n], ...periods.map((b) => -b[n])]),
            ['Net income', ...periods.map(pnl)],
          ];
    const range = asOf
      ? 'Through ' + (to || 'all dates')
      : (from || 'First entry') + ' to ' + (to || 'last entry');
    $('count').textContent = range;
    table(
      columns,
      report
        .map(
          ([label, ...values]) =>
            `<tr class="${/^(Total|Net)/.test(label) ? 'sum' : ''}"><td>${label}</td>${values.map((v) => '<td>' + money(v || 0) + '</td>').join('')}</tr>`,
        )
        .join(''),
      [
        [pages[view], range],
        columns,
        ...report.map(([label, ...values]) => [label, ...values.map((v) => v / 100)]),
      ],
    );
  }
}
const monthLabel = (m) =>
  new Date(m + '-15T12:00:00').toLocaleDateString('en-US', { month: 'short', year: '2-digit' });
const paymentButtons = (bills) =>
  document
    .querySelectorAll('[data-pay]')
    .forEach((el) => (el.onclick = () => payment(bills.get(el.dataset.pay))));
function overview(rows) {
  const { bills, reversed } = ledger(rows);
  const months = Array.from({ length: 6 }, (_, i) => on(i - 5, 1).slice(0, 7));
  const byMonth = months.map((m) => balances(rows.filter((r) => r.date.startsWith(m))));
  const now = balances(rows.filter((r) => r.date <= day(0)));
  const open = [...bills.values()].filter((r) => r.open).sort((a, b) => a.invoice.due.localeCompare(b.invoice.due));
  const due = open.filter((r) => bucket(r) !== 'Later');
  const overdue = open.filter((r) => r.status === 'Overdue').reduce((n, r) => n + r.open, 0);
  // Closing cash for each day that has cash movements.
  const daily = new Map();
  let cash = 0;
  for (const r of [...rows].sort((a, b) => a.date.localeCompare(b.date))) {
    if ((r.debit && r.credit) || r.date > day(0)) continue;
    cash += r.debit === 0 ? r.amount : -r.amount;
    daily.set(r.date, cash);
  }
  const points = [...daily].map(([date, value]) => ({ date, value }));
  if (points.length && points.at(-1).date < day(0)) points.push({ date: day(0), value: cash });
  const recent = rows
    .map((r, i) => [r, i])
    .sort(([a, i], [b, j]) => b.date.localeCompare(a.date) || j - i)
    .slice(0, 7)
    .map(([r]) => r);
  const totals = expenses
    .map((n) => ({ n, amount: byMonth.reduce((sum, b) => sum + b[n], 0) }))
    .filter((e) => e.amount > 0)
    .sort((a, b) => b.amount - a.amount);
  const most = totals[0]?.amount || 1;
  $('screen').innerHTML = `
 <div class="toolbar"><div><h1>Overview</h1></div><div class="actions"><button id="add">+ New entry</button><button class="primary" id="issue">+ New invoice</button></div></div>
 <section class="stats" id="stats"></section>
 <div class="dash">
 <section class="panel pad wide"><h2>Cash balance</h2><div id="cashChart"></div></section>
 <section class="panel pad"><div class="row"><h2>Revenue and expenses</h2><span class="grow"></span><span class="key"><span><i style="background:var(--v0)"></i>Revenue</span><span><i style="background:var(--v1)"></i>Expenses</span></span></div><div id="monthChart"></div><p>Choose a month to open its profit and loss.</p></section>
 <section class="panel pad"><h2>Where the money goes</h2><p>Expenses over six months</p><div class="spend">${totals.map(({ n, amount }) => `<button data-account="${n}"><span>${accounts[n]}</span><i><b style="width:${(amount / most) * 100}%"></b></i><strong>${money(amount)}</strong></button>`).join('') || '<p class="empty">No expenses yet.</p>'}</div></section>
 <section class="panel pad"><h2>Collect next</h2>${due.map((r) => `<div class="due-row">${monogram(r.invoice.customer)}<div><b>${esc(r.invoice.customer)}</b><small><button class="link" data-bill="${esc(r.id)}">${number(r.invoice.number)}</button> · <span class="${r.status === 'Overdue' ? 'bad' : ''}">${r.status === 'Overdue' ? Math.round((Date.parse(day(0)) - Date.parse(r.invoice.due)) / 86400000) + (day(-1) === r.invoice.due ? ' day late' : ' days late') : 'due ' + short(r.invoice.due)}</span></small></div><strong>${money(r.open)}</strong><button data-pay="${esc(r.id)}">Record payment</button></div>`).join('') || '<p class="empty">Nothing is due this week.</p>'}</section>
 <section class="panel pad"><h2>Recent entries</h2>${recent.map((r) => `<div class="due-row"><div><b>${esc(r.memo)}</b><small>${short(r.date)} · ${accounts[r.debit]} ← ${accounts[r.credit]}</small></div><strong>${money(r.amount)}</strong></div>`).join('') || '<p class="empty">No entries yet.</p>'}</section>
 </div>`;
  const current = byMonth.at(-1);
  metrics([
    ['wallet', 'Cash today', money(cash)],
    ['invoice', 'Owed to you', money(now[1])],
    ['clock', 'Overdue', money(overdue), overdue > 0],
    ['chart', 'Net income this month', money(pnl(current)), pnl(current) < 0],
  ]);
  trendChart($('cashChart'), { points, label: 'Cash balance by day', format: money, axis: compactMoney });
  barChart($('monthChart'), {
    label: 'Revenue and expenses by month',
    format: money,
    axis: compactMoney,
    series: [
      { name: 'Revenue', color: 'var(--v0)' },
      { name: 'Expenses', color: 'var(--v1)' },
    ],
    groups: months.map((m, i) => ({
      label: new Date(m + '-15T12:00:00').toLocaleDateString('en-US', { month: 'short' }),
      values: [-byMonth[i][5], spent(byMonth[i])].map((v) => Math.max(0, v)),
      run() {
        from = m + '-01';
        to = on(i - 5, 31);
        location.hash = 'profit';
      },
    })),
  });
  $('issue').onclick = () => newInvoice([...bills.values()]);
  $('add').onclick = () => entry();
  paymentButtons(bills);
  document
    .querySelectorAll('[data-bill]')
    .forEach((el) => (el.onclick = () => detail(bills.get(el.dataset.bill), reversed)));
  document.querySelectorAll('[data-account]').forEach(
    (el) =>
      (el.onclick = () => {
        account = el.dataset.account;
        from = to = '';
        location.hash = 'journal';
      }),
  );
}
function addRow(r) {
  return save({ rows: { put: [r] } });
}
function newInvoice(all) {
  const n = 1 + Math.max(0, ...all.map((r) => r.invoice.number));
  modal(
    'New invoice',
    fields(
      [
        'From',
        '<input name="seller" maxlength="80" required value="' + esc(all.at(-1)?.invoice.seller) + '">',
      ],
      [
        'Bill to',
        '<input name="customer" list="customers" maxlength="80" required placeholder="Customer"><datalist id="customers">' +
          [...new Set(all.map((r) => r.invoice.customer))]
            .map((c) => '<option value="' + esc(c) + '"></option>')
            .join('') +
          '</datalist>',
      ],
    ) +
      '<div class="triple">' +
      fields(
        [
          'Number',
          '<input name="number" type="number" min="1" max="999999" required value="' + n + '">',
        ],
        ['Issued', dateField()],
        ['Due', dateField(day(30)).replace('name="date"', 'name="due"')],
      ) +
      '</div>' +
      '<section id="items"></section><div class="row"><button id="line" type="button">+ Add item</button><strong>Total <output id="total"></output></strong></div><p>Posts to receivables and sales. Use a reversal to correct an issued invoice.</p>',
    'Issue invoice',
    async (f) => {
      const invoice = {
        seller: f.seller.trim(),
        customer: f.customer.trim(),
        number: +f.number,
        due: f.due,
        items: read(),
      };
      if (!invoice.seller || !invoice.customer || invoice.items.some((i) => !i.name))
        throw Error('Enter names for both parties and every item.');
      if (all.some((r) => r.invoice.number === invoice.number))
        throw Error('Choose a different invoice number.');
      if (f.date > f.due) throw Error('Due date must be on or after issue.');
      if (total(invoice.items) > 1000000000) throw Error('Invoice limit is $10,000,000.');
      await addRow(issue(invoice, f.date));
      statusFilter = 'All invoices';
      search = '';
      location.hash = 'invoices';
      render();
      notice('Invoice issued.');
    },
  );
  const read = () =>
    Array.from($('items').children, (row) => ({
      name: row.querySelector('[name=item]').value.trim(),
      quantity: +row.querySelector('[name=qty]').value,
      price: cents(row.querySelector('[name=price]').value),
    }));
  function recalc() {
    $('total').textContent = money(total(read()));
    $('line').disabled = read().length >= 20;
    $('items')
      .querySelectorAll('button')
      .forEach((el) => (el.disabled = read().length === 1));
  }
  $('items').oninput = recalc;
  $('line').onclick = () => {
    $('items').insertAdjacentHTML(
      'beforeend',
      '<div class="item">' +
        fields(
          ['Description', '<input name="item" maxlength="80" required>'],
          ['Qty', '<input name="qty" type="number" required min="1" max="100000" value="1">'],
          ['Price (USD)', moneyField('price')],
        ) +
        '<button type="button" aria-label="Remove item">×</button></div>',
    );
    const row = $('items').lastElementChild;
    row.querySelector('button').onclick = () => {
      row.remove();
      recalc();
    };
    recalc();
  };
  $('line').click();
}

function detail(r, reversed) {
  const i = r.invoice;
  modal(
    number(i.number),
    `<div class="row"><strong>${esc(i.seller)}</strong><span class="tag ${r.status}">${r.status}</span></div>
 <div class="row"><div><small>Bill to</small><h2>${esc(i.customer)}</h2></div><p>Issued ${dateLabel(r.date)}<br>Due ${dateLabel(i.due)}</p></div>
 <div class="scroll"><table class="paper"><thead><tr><th>Description</th><th>Qty</th><th>Price</th><th>Amount</th></tr></thead><tbody>
 ${i.items.map((l) => `<tr><td>${esc(l.name)}</td><td>${l.quantity}</td><td>${money(l.price)}</td><td>${money(l.quantity * l.price)}</td></tr>`).join('')}</tbody></table></div>
 <div class="row"><b>Total</b><b>${money(r.amount)}</b></div>
 ${r.payments.map((p) => `<div class="row"><div><small>${dateLabel(p.date)}</small><div>${esc(p.memo)}</div></div><b>${money(p.reverse ? p.amount : -p.amount)}</b>${p.reverse || reversed.has(p.id) ? '' : `<button type="button" data-undo="${esc(p.id)}">Reverse</button>`}</div>`).join('')}
 <div class="row due"><b>Balance due</b><b>${money(r.open)}</b></div>`,
    'Done',
    async () => {},
    `<button type="button" id="print">Print / PDF</button>${r.open && !r.paid ? '<button type="button" id="void">Void</button>' : ''}${r.open ? '<button type="button" id="pay">Record payment</button>' : ''}`,
  );
  if ($('pay')) $('pay').onclick = () => payment(r);
  if ($('void')) $('void').onclick = () => entry(r, r);
  document.querySelectorAll('[data-undo]').forEach(
    (el) =>
      (el.onclick = () =>
        entry(
          r.payments.find((p) => p.id === el.dataset.undo),
          r,
        )),
  );
  $('print').onclick = () => {
    const paper = document.createElement('section');
    paper.id = 'printout';
    paper.innerHTML = form.innerHTML;
    paper.querySelectorAll('button,.actions,#warn').forEach((el) => el.remove());
    document.body.append(paper);
    window.print();
    paper.remove();
  };
}
function payment(r) {
  const i = r.invoice;
  modal(
    'Record payment',
    `<p>${number(i.number)} · ${esc(i.customer)} · ${money(r.open)} outstanding</p>` +
      fields(
        ['Date', dateField(r.last > day(0) ? r.last : day(0))],
        ['Amount (USD)', moneyField('amount', 0.01, r.open / 100)],
        [
          'Payment reference',
          '<input name="memo" maxlength="60" placeholder="Check or transfer reference">',
        ],
      ) +
      '<p>Partial payments are welcome. Cash increases and receivables decrease.</p>',
    'Record payment',
    async (f) => {
      if (f.date < r.last) throw Error('Use a date on or after ' + dateLabel(r.last) + '.');
      const amount = cents(f.amount);
      await addRow({
        id: id(),
        date: f.date,
        amount,
        memo: number(i.number) + ' · ' + (f.memo.trim() || 'Payment'),
        debit: 0,
        credit: 1,
        payment: r.id,
      });
      notice(money(amount) + ' received. ' + money(r.open - amount) + ' remaining.');
    },
  );
  form.elements.amount.value = (r.open / 100).toFixed(2);
}

function entry(old, bill) {
  if (old?.invoice && bill.paid) {
    notice('Reverse payments on this invoice before voiding it.', true);
    return;
  }
  const earliest = bill?.last || old?.date || '2000-01-01';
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
    fields(['Date', dateField(earliest > day(0) ? earliest : day(0))]) + details,
    old ? 'Post reversal' : 'Post entry',
    async (f) => {
      if (f.date < earliest) throw Error('Use a date on or after ' + dateLabel(earliest) + '.');
      if (!old && !f.memo.trim()) throw Error('Enter a description.');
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
            amount: cents(f.amount),
            debit: +f.debit,
            credit: +f.credit,
          };
      await addRow({ ...row, date: f.date, id: id() });
      search = account = from = to = '';
      location.hash = 'journal';

      render();
      notice('Entry posted.');
    },
  );
}
function bucket(r) {
  if (!r.open) return '';
  return r.status === 'Overdue' ? 'Overdue' : r.invoice.due <= day(7) ? 'Next 7 days' : 'Later';
}
function monogram(name) {
  const initials = name
    .trim()
    .split(/ +/)
    .slice(0, 2)
    .map((v) => v[0])
    .join('')
    .toUpperCase();
  return `<span class="initials shade${name.charCodeAt(0) % 4}" aria-hidden="true">${esc(initials)}</span>`;
}
findRecords = () => {
  const { bills, reversed } = ledger(state.doc.rows);
  return [...bills.values()].map((r) => ({
    icon: 'invoice',
    label: number(r.invoice.number) + ' · ' + r.invoice.customer,
    note: r.status + ' · ' + money(r.amount),
    keywords: r.invoice.items.map((i) => i.name).join(' '),
    run: () => detail(r, reversed),
  }));
};
quickActions = () => [
  {
    icon: 'invoice',
    label: 'New invoice',
    run: () => newInvoice([...ledger(state.doc.rows).bills.values()]),
  },
  { icon: 'journal', label: 'New journal entry', run: () => entry() },
];
start();

// Keep local selections through live journal refreshes, but never apply
// pending matches to another workspace or a different opening balance.
let statementDraft;
function reconcile(rows) {
  const statements = state.doc.statements,
    previous = statements.at(-1);
  const cleared = new Set(statements.flatMap((s) => s.ids));
  const opening = previous?.balance || 0;
  const transactions = rows
    .filter((r) => (r.debit === 0 || r.credit === 0) && !cleared.has(r.id))
    .sort((a, b) => a.date.localeCompare(b.date));
  const earliest = previous ? plus(previous.date, 1) : '2000-01-01';
  const movement = (r) => (r.debit === 0 ? r.amount : -r.amount);
  $('screen').innerHTML = `
 <div class="toolbar"><div><div class="eyebrow">Cash · USD</div><h1>Reconcile</h1></div>
 <button id="export" aria-label="Export CSV" title="Export CSV">${glyph('download')}<span>Export CSV</span></button></div>
 <p>Check each transaction that appears on your statement. Unchecked entries carry forward. <button class="link" id="sample">Try a sample bank statement</button></p>
 <div class="filters"><label>Statement ending ${dateField(earliest > day(0) ? earliest : day(0))}</label>
 <label>Closing balance ${moneyField('close', -5000000000, 5000000000)}</label>
 <button class="primary" id="finish">Finish reconciliation</button></div>
 <section class="stats" id="stats"></section>
 <section class="panel" id="cash"></section><section id="history"></section>`;
  const ending = document.querySelector('.filters input[type=date]'),
    close = document.querySelector('.filters [name=close]');
  ending.min = earliest;
  if (
    statementDraft?.board !== state.board ||
    statementDraft.epoch !== state.epoch ||
    statementDraft.count !== statements.length
  ) {
    statementDraft = { board: state.board, epoch: state.epoch, count: statements.length, ids: new Set() };
  }
  if (statementDraft.date) ending.value = statementDraft.date;
  if (statementDraft.close) close.value = statementDraft.close;
  const selected = statementDraft.ids;
  const eligible = () => transactions.filter((r) => r.date <= ending.value);
  function update() {
    statementDraft.date = ending.value;
    statementDraft.close = close.value;
    const matches = eligible().filter((r) => selected.has(r.id));
    const movementTotal = matches.reduce((s, r) => s + movement(r), 0);
    const diff = cents(close.value) - opening - movementTotal;
    const ready = close.value !== '' && close.validity.valid && ending.validity.valid;
    metrics([
      ['wallet', 'Opening balance', money(opening)],
      ['checklist', 'Net cleared', money(movementTotal)],
      ['done', 'Cleared balance', money(opening + movementTotal)],
      ['bank', 'Difference', ready ? money(diff) : '…', ready && diff !== 0],
    ]);
    $('finish').disabled = !ready || diff !== 0 || !matches.length;
  }

  function draw() {
    const list = eligible();
    $('cash').innerHTML =
      (list.length > 1
        ? `<label class="cash-row all"><input type="checkbox" id="all" ${list.every((r) => selected.has(r.id)) ? 'checked' : ''}><span>Check all ${list.length} transactions</span></label>`
        : '') +
        list
        .map(
          (r) =>
            `<label class="cash-row"><input type="checkbox" value="${esc(r.id)}" ${selected.has(r.id) ? 'checked' : ''}><span><small>${dateLabel(r.date)}</small>${esc(r.memo)}</span><b>${money(movement(r))}</b></label>`,
        )
        .join('') || '<div class="empty">No open cash transactions through this date.</div>';
    if ($('all'))
      $('all').onclick = (e) => {
        for (const r of list) selected[e.target.checked ? 'add' : 'delete'](r.id);
        draw();
      };
    update();
  }
  $('cash').onchange = (e) => {
    if (e.target.id === 'all') return;
    if (e.target.checked) selected.add(e.target.value);
    else selected.delete(e.target.value);
    update();
  };
  ending.onchange = draw;
  // The sample bank has not cleared the latest payment yet, so one entry stays open.
  $('sample').onclick = () => {
    const end = on(-1, 31) >= earliest ? on(-1, 31) : day(0);
    const list = transactions.filter((r) => r.date <= end);
    if (end < earliest || list.length < 2) return notice('Add more cash entries to try a sample statement.');
    ending.value = end;
    close.value = ((opening + list.slice(0, -1).reduce((n, r) => n + movement(r), 0)) / 100).toFixed(2);
    selected.clear();
    draw();
    notice('Sample statement filled in. One transaction has not reached the bank. Can you find it?');
  };
  close.oninput = update;
  draw();
  $('export').onclick = () =>
    download('reconciliation', [
      ['Statement date', ending.value],
      ['Opening balance', opening / 100],
      ['Closing balance', close.value],
      ['Date', 'Description', 'Transaction USD', 'Matched'],
      ...eligible().map((r) => [r.date, r.memo, movement(r) / 100, selected.has(r.id) ? 'Yes' : 'No']),
    ]);
  $('finish').onclick = () => {
    const ids = eligible()
      .filter((r) => selected.has(r.id))
      .map((r) => r.id);
    const statement = { date: ending.value, balance: cents(close.value), ids };
    modal(
      'Close statement?',
      `<p>Confirm ${ids.length} matches through ${dateLabel(statement.date)}. The closing balance of ${money(statement.balance)} becomes your next opening balance. Closed statements are permanent.</p>`,
      'Confirm',
      async () => {
        await save({ statements: [statement] });
        notice('Statement reconciled.');
      },
    );
  };
  if (previous) {
    $('history').innerHTML =
      '<h2>Closed statements</h2><div class="panel">' +
      statements
        .map(
          (s, i) =>
            `<div class="cash-row"><div>${dateLabel(s.date)} · ${s.ids.length} matched</div><b>${money(s.balance)}</b><button data-statement="${i}">Export CSV</button></div>`,
        )
        .reverse()
        .join('') +
      '</div>';
    document.querySelectorAll('[data-statement]').forEach(
      (el) =>
        (el.onclick = () => {
          const i = +el.dataset.statement,
            s = statements[i];
          download('statement-' + s.date, [
            ['Statement date', s.date],
            ['Opening balance', (statements[i - 1]?.balance || 0) / 100],
            ['Closing balance', s.balance / 100],
            ['Date', 'Description', 'Transaction USD'],
            ...rows.filter((r) => s.ids.includes(r.id)).map((r) => [r.date, r.memo, movement(r) / 100]),
          ]);
        }),
    );
  }
}
