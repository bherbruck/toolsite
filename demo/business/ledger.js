const accounts = ['Cash', 'Receivables', 'Equipment', 'Payables', 'Equity', 'Sales', 'Supplies', 'Rent'];
const choices = (n) =>
  accounts
    .map(
      (label, i) =>
        '<option value="' + i + '" ' + (i === n ? 'selected' : '') + '>' + label + '</option>',
    )
    .join('');
const pages = {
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
function seed() {
  const seller = 'Maple Works';
  const a = issue(
    {
      seller,
      customer: 'Greenbank Studio',
      number: 1001,
      due: day(-4),
      items: [
        { name: 'Design work', quantity: 12, price: 13500 },
        { name: 'Prototype', quantity: 1, price: 20000 },
      ],
    },
    day(-18),
  );
  const b = issue(
    {
      seller,
      customer: 'Copper Press',
      number: 1002,
      due: day(6),
      items: [{ name: 'Display stands', quantity: 8, price: 5600 }],
    },
    day(-8),
  );
  const c = issue(
    {
      seller,
      customer: 'Fairview Books',
      number: 1003,
      due: day(4),
      items: [{ name: 'Oak shelf', quantity: 4, price: 8000 }],
    },
    day(-3),
  );
  const row = (d, memo, debit, credit, amount) => ({
    date: day(d),
    memo,
    debit,
    credit,
    amount,
    id: id(),
  });
  return {
    rows: [
      row(-26, 'Owner contribution', 0, 4, 1800000),
      row(-24, 'Workshop lease', 7, 0, 210000),
      row(-20, 'Equipment on credit', 2, 3, 328000),
      a,
      row(-16, 'Retail receipts', 0, 5, 468000),
      row(-13, 'Packing supplies', 6, 0, 53500),
      b,
      { ...row(-6, 'INV-1002 · Bank transfer', 0, 1, b.amount), payment: b.id },
      row(-4, 'Supplier payment', 3, 0, 100000),
      c,
      { ...row(-1, 'INV-1001 · Partial payment', 0, 1, 90000), payment: a.id },
    ],
  };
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
const route = () => (Object.hasOwn(pages, location.hash.slice(1)) ? location.hash.slice(1) : 'invoices');
function render() {
  const rows = state.doc.rows,
    view = route();
  workspaceNav(Object.entries(pages), view);
  if (view === 'reconcile') return reconcile(rows);
  const { bills, reversed, byID } = ledger(rows);
  const all = [...bills.values()];
  const period = rows.filter((r) => (!to || r.date <= to) && (!from || r.date >= from));
  const closing = balances(rows.filter((r) => !to || r.date <= to)),
    activity = balances(period);
  const pnl = (b) => -b[5] - b[6] - b[7];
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
        document
          .querySelectorAll('[data-pay]')
          .forEach((el) => (el.onclick = () => payment(bills.get(el.dataset.pay))));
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
    const columns = trial ? ['Account', 'Debit', 'Credit'] : [pages[view], 'USD'];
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
            ['Sales', -activity[5]],
            ['Supplies', -activity[6]],
            ['Rent', -activity[7]],
            ['Net income', pnl(activity)],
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
function addRow(r) {
  return save({ ...state.doc, rows: [...state.doc.rows, r] });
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
  const statements = state.doc.statements || [],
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
 <p>Check each transaction that appears on your statement. Unchecked entries carry forward.</p>
 <div class="filters"><label>Statement ending ${dateField(earliest > day(0) ? earliest : day(0))}</label>
 <label>Closing balance ${moneyField('close', -5000000000, 5000000000)}</label>
 <button class="primary" id="finish">Finish reconciliation</button></div>
 <section class="stats" id="stats"></section>
 <section class="panel" id="cash"></section><section id="history"></section>`;
  const ending = document.querySelector('.filters input[type=date]'),
    close = document.querySelector('.filters [name=close]');
  ending.min = earliest;
  if (statementDraft?.board !== state.board || statementDraft?.count !== statements.length) {
    statementDraft = { board: state.board, count: statements.length, ids: new Set() };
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
    $('cash').innerHTML =
      eligible()
        .map(
          (r) =>
            `<label class="cash-row"><input type="checkbox" value="${esc(r.id)}" ${selected.has(r.id) ? 'checked' : ''}><span><small>${dateLabel(r.date)}</small>${esc(r.memo)}</span><b>${money(movement(r))}</b></label>`,
        )
        .join('') || '<div class="empty">No open cash transactions through this date.</div>';
    update();
  }
  $('cash').onchange = (e) => {
    if (e.target.checked) selected.add(e.target.value);
    else selected.delete(e.target.value);
    update();
  };
  ending.onchange = draw;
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
        await save({ ...state.doc, statements: [...statements, statement] });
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
