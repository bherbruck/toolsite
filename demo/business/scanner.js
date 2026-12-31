// Load the local decoder only when scanning or printing. Camera frames stay on this device.
let scannerLibrary,
  cameraSession,
  lastSku = '';
function loadScanner() {
  if (!scannerLibrary)
    scannerLibrary = new Promise((resolve, reject) => {
      const script = document.createElement('script');
      script.src = './zxing-browser.min.js';
      script.onload = () => resolve(window.ZXingBrowser);
      script.onerror = () => {
        scannerLibrary = null;
        reject(Error('Could not load barcode tools.'));
      };
      document.head.append(script);
    });
  return scannerLibrary;
}
function stopCamera(message = 'Camera off.') {
  const session = cameraSession;
  if (!session) return;
  cameraSession = null;
  clearTimeout(session.timeout);
  session.controls?.stop();
  session.stream?.getTracks().forEach((t) => t.stop());
  session.video.srcObject = null;
  session.video.remove();
  session.button.textContent = 'Use camera';
  session.status.textContent = message;
}
window.addEventListener('hashchange', () => {
  stopCamera();
  lastSku = '';
});
window.addEventListener('pagehide', () => stopCamera());
document.addEventListener('visibilitychange', () => {
  if (document.hidden) stopCamera();
});
dlg.addEventListener('beforetoggle', () => stopCamera());

async function startCamera(lookup) {
  if (cameraSession) {
    stopCamera();
    return;
  }
  const status = $('cameraStatus'),
    button = $('camera'),
    video = document.createElement('video');
  if (!navigator.mediaDevices?.getUserMedia) {
    status.textContent = 'Camera unavailable. Use a USB scanner or type a SKU below.';
    return;
  }
  const session = { button, status, video };
  cameraSession = session;
  button.textContent = 'Stop camera';
  status.textContent = 'Waiting for camera permission…';
  video.muted = true;
  video.playsInline = true;
  video.autoplay = true;
  video.setAttribute('aria-label', 'Live barcode scanner');
  const failed = () => {
    if (cameraSession === session)
      stopCamera('Camera unavailable. Check camera permissions or enter a SKU below.');
  };
  session.timeout = setTimeout(() => {
    if (cameraSession === session) stopCamera('Camera timed out. Try again or type a SKU.');
  }, 90000);
  try {
    const lib = await loadScanner();
    if (cameraSession !== session) return;
    const stream = await navigator.mediaDevices.getUserMedia({
      video: { facingMode: { ideal: 'environment' }, width: { ideal: 1280 } },
      audio: false,
    });
    // Navigation or a canceled permission prompt can invalidate the request.
    if (cameraSession !== session) {
      stream.getTracks().forEach((t) => t.stop());
      return;
    }
    session.stream = stream;
    stream.getTracks().forEach((t) => t.addEventListener('ended', failed));
    video.onerror = failed;
    $('preview').append(video);
    status.textContent = 'Center a barcode or QR label in the camera frame.';
    const reader = new lib.BrowserMultiFormatReader();
    const controls = await reader.decodeFromStream(stream, video, (result, error, active) => {
      if (cameraSession !== session) return;
      session.controls = active;
      if (result) lookup(result.getText());
      // The decoder retries ordinary misses and shuts down the stream on fatal errors.
      else if (error)
        queueMicrotask(() => {
          if (!stream.active) failed();
        });
    });
    if (cameraSession !== session) controls.stop();
    else session.controls = controls;
  } catch {
    failed();
  }
}
function renderScanner() {
  stopCamera();
  $('screen').innerHTML = `
 <div class="toolbar"><div><div class="eyebrow">Warehouse 01</div><h1>Scan barcode</h1></div><a href="#labels">Print shelf labels</a></div>
 <div class="scanner">
 <section class="panel pad">
 <div class="row"><h2>Camera</h2><button id="camera" class="primary">Use camera</button></div>
 <div id="preview"></div>
 <p id="cameraStatus" role="status">Scan a barcode or QR code containing the item SKU. Video stays on this device.</p>
 <form id="lookup">
 <label for="barcode">USB scanner or keyboard</label>
 <div class="actions"><input id="barcode" required autocomplete="off" autocapitalize="characters" spellcheck="false" placeholder="Scan or type a SKU"><button>Look up</button></div>
 <small>With the field selected, scan and press Enter.</small></form>
 </section>
 <section id="lookupResult" class="panel pad" aria-live="polite"><h2>Item details</h2>
 <p>Scan an item to view its bin, receive stock or issue units.</p></section>
 </div>`;
  const input = $('barcode'),
    result = $('lookupResult');
  function lookup(raw) {
    stopCamera();
    input.value = '';
    input.focus({ preventScroll: true });
    const sku = raw.trim().toUpperCase();
    if (!sku || sku.length > 24 || /[\x00-\x1f]/.test(sku)) {
      result.innerHTML = '<p class="bad">Use a label containing only the SKU, up to 24 characters.</p>';
      return;
    }
    lastSku = sku;
    const i = inventory().items.get(sku);
    if (!i) {
      result.innerHTML = `<h2>No match for ${esc(sku)}</h2><p>Record this SKU as an inventory item to start tracking it.</p><button id="createSku">+ Add item</button>`;
      $('createSku').onclick = () => adjust(null, 1, sku);
      return;
    }
    result.innerHTML = `
 <div class="row"><h2>${esc(i.name)}</h2><span class="tag">Bin ${esc(i.bin)}</span></div>
 <p>${esc(i.sku)} · ${money(i.cost)} per unit</p>
 <dl><dt>On hand</dt><dd class="${i.qty <= i.min ? 'bad' : ''}">${i.qty}</dd>
 <dt>On order</dt><dd>${i.inbound}</dd><dt>Reorder point</dt><dd>${i.min}</dd></dl>
 <div class="actions"><button class="primary" id="scanReceive">Receive</button><button id="scanIssue" ${i.qty ? '' : 'disabled'}>Issue</button><a href="#events?q=${esc(encodeURIComponent(sku))}">History</a></div>
 ${i.inbound ? '<p>For an existing order, <a href="#orders">receive against the purchase order</a>.</p>' : ''}`;
    $('scanReceive').onclick = () => adjust(i);
    $('scanIssue').onclick = () => adjust(i, -1);
  }
  $('camera').onclick = () => startCamera(lookup);
  $('lookup').onsubmit = (e) => {
    e.preventDefault();
    lookup(input.value);
  };
  if (lastSku) lookup(lastSku);
  else if (matchMedia('(pointer:fine)').matches) input.focus({ preventScroll: true });
}

async function renderLabels() {
  const { all } = inventory();
  $('screen').innerHTML = `
 <div class="toolbar"><div><div class="eyebrow">Warehouse 01</div><h1>Shelf labels</h1></div>
 <button class="primary" id="printLabels" disabled>Print labels</button></div>
 <div class="filters"><input id="labelQuery" type="search" placeholder="Filter by item, SKU or bin" aria-label="Filter labels">
 <small id="labelCount" role="status">Preparing QR codes…</small></div>
 <section id="labelsGrid" aria-label="Printable labels"></section>`;
  const target = $('labelsGrid');
  try {
    const lib = await loadScanner();
    if (!target.isConnected) return;
    const writer = new lib.BrowserQRCodeSvgWriter();
    const entries = all
      .sort((a, b) => a.bin.localeCompare(b.bin))
      .map((item) => {
        const label = document.createElement('article');
        label.innerHTML = `<div><small>BIN ${esc(item.bin)}</small><h3>${esc(item.name)}</h3><b>${esc(item.sku)}</b></div>`;
        const qr = writer.write(item.sku, 180, 180);
        qr.setAttribute('aria-hidden', 'true');
        label.prepend(qr);
        target.append(label);
        return { label, text: [item.name, item.bin, item.sku].join(' ').toLowerCase() };
      });
    const update = () => {
      const q = $('labelQuery').value.trim().toLowerCase();
      let count = 0;
      for (const { text, label } of entries) {
        label.hidden = !text.includes(q);
        if (!label.hidden) count++;
      }
      $('printLabels').disabled = !count;
      $('labelCount').textContent = count + ' of ' + entries.length + ' labels selected';
    };
    $('labelQuery').oninput = update;
    $('printLabels').onclick = () => window.print();
    update();
  } catch {
    if (target.isConnected) $('labelCount').textContent = 'Cannot generate labels. Reload to try again.';
  }
}
