// Phase B: Text-Based PDF Synchronized Split-View Bilingual Reader
// Uses vendored Apache-2.0 pdfjs-dist (app/ui/vendor/pdfjs/) + Rust geometric
// 1-col/2-col block reconstruction (`reconstruct_pdf_page`) + persistent per-PDF cache.
// Strictly manual-only / opt-in page translation (D-03 / D-003). Zero innerHTML anywhere.

(function initPdfReader() {
  const ui = window.__hyUi;
  if (!ui) return;

  const { invoke, appendClickableText } = ui;

  const pdfShell = document.getElementById('pdf-reader-shell');
  const pdfPrevBtn = document.getElementById('pdf-prev');
  const pdfNextBtn = document.getElementById('pdf-next');
  const pdfPageInput = document.getElementById('pdf-page-input');
  const pdfPageTotal = document.getElementById('pdf-page-total');
  const pdfZoomOutBtn = document.getElementById('pdf-zoom-out');
  const pdfZoomInBtn = document.getElementById('pdf-zoom-in');
  const pdfZoomFitBtn = document.getElementById('pdf-zoom-fit');
  const pdfZoomLabel = document.getElementById('pdf-zoom-label');
  const pdfLayoutToggle = document.getElementById('pdf-layout-toggle');
  const pdfAutoPageCb = document.getElementById('pdf-auto-page');
  const pdfTranslatePageBtn = document.getElementById('pdf-translate-page');
  const pdfStopBtn = document.getElementById('pdf-stop');
  const pdfSplit = document.getElementById('pdf-split');
  const pdfCanvasPane = document.getElementById('pdf-canvas-pane');
  const pdfCanvasStage = document.getElementById('pdf-canvas-stage');
  const pdfCanvas = document.getElementById('pdf-canvas');
  const pdfTextLayer = document.getElementById('pdf-text-layer');
  const pdfBiPane = document.getElementById('pdf-bi-pane');
  const pdfPageStatus = document.getElementById('pdf-page-status');
  const pdfSendPhotoBtn = document.getElementById('pdf-send-photo');
  const pdfBiList = document.getElementById('pdf-bi-list');

  // Shared Document header elements
  const docMetaBar = document.getElementById('doc-meta-bar');
  const docTitleEl = document.getElementById('doc-title');
  const docFormatPill = document.getElementById('doc-format-pill');
  const docProgressText = document.getElementById('doc-progress-text');
  const docProgressWrap = document.getElementById('doc-progress-wrap');
  const docProgressFill = document.getElementById('doc-progress-fill');

  let pdfjsLib = null;
  let pdfDoc = null;
  let pdfMeta = null; // { title, doc_hash, byte_len }
  let pdfPageNum = 1;
  let pdfTotalPages = 0;
  let pdfScale = 1.15;
  let pdfFitWidth = true;
  let pdfLayout = localStorage.getItem('hy_pdf_layout') || 'split'; // 'split' | 'pdf' | 'bilingual'
  let pdfDisplayMode = window.__hyPhotoDoc?.getDocDisplayMode?.() || 'bilingual';
  let pdfPageBlocks = new Map(); // pageNum -> DocBlock[]
  let pdfTranslations = {}; // block_hash -> DocBlockTranslation
  let pdfTranslating = false;
  let pdfCancelFlag = false;
  let activeRenderTask = null;
  let renderGeneration = 0;

  async function ensurePdfJs() {
    if (pdfjsLib) return pdfjsLib;
    const mod = await import('./vendor/pdfjs/pdf.min.mjs');
    mod.GlobalWorkerOptions.workerSrc = new URL('./vendor/pdfjs/pdf.worker.min.mjs', window.location.href).href;
    pdfjsLib = mod;
    return pdfjsLib;
  }

  function showErr(msg) {
    window.__hyPhotoDoc?.showDocError?.(msg || '');
  }

  function fnv1a64HexBytes(u8) {
    // BigInt FNV-1a 64-bit matching Rust vision::fnv1a_64_hex
    let hash = 0xcbf29ce484222325n;
    const prime = 0x100000001b3n;
    const mask = 0xffffffffffffffffn;
    for (let i = 0; i < u8.length; i += 1) {
      hash ^= BigInt(u8[i]);
      hash = (hash * prime) & mask;
    }
    return hash.toString(16).padStart(16, '0');
  }

  function syncLayoutUI() {
    pdfLayoutToggle.querySelectorAll('.tr-seg-btn').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.pdfLayout === pdfLayout);
    });
    pdfSplit.classList.remove('layout-split', 'layout-pdf', 'layout-bilingual');
    pdfSplit.classList.add(`layout-${pdfLayout}`);
    pdfCanvasPane.classList.toggle('hidden', pdfLayout === 'bilingual');
    pdfBiPane.classList.toggle('hidden', pdfLayout === 'pdf');
  }

  pdfLayoutToggle.addEventListener('click', (ev) => {
    const btn = ev.target.closest('.tr-seg-btn');
    if (!btn) return;
    pdfLayout = btn.dataset.pdfLayout || 'split';
    localStorage.setItem('hy_pdf_layout', pdfLayout);
    syncLayoutUI();
    if (pdfDoc && pdfLayout !== 'bilingual' && pdfFitWidth) {
      renderCurrentPage(false);
    }
  });
  syncLayoutUI();

  function updateProgress() {
    if (!pdfDoc || !pdfMeta) return;
    const blocks = pdfPageBlocks.get(pdfPageNum) || [];
    const translatable = blocks.filter((b) => b.translatable);
    let done = 0;
    let cached = 0;
    for (const b of translatable) {
      const tr = pdfTranslations[b.hash];
      if (tr) {
        done += 1;
        if (tr.cached) cached += 1;
      }
    }
    const pct = translatable.length > 0 ? Math.round((done / translatable.length) * 100) : 100;
    docProgressText.textContent = `Page ${pdfPageNum} / ${pdfTotalPages} · ${done} / ${translatable.length} blocks translated${cached > 0 ? ` (${cached} cached)` : ''}`;
    docProgressFill.style.width = `${pct}%`;
    docProgressWrap.classList.remove('hidden');
    pdfTranslatePageBtn.disabled = pdfTranslating || translatable.length === 0;
    pdfTranslatePageBtn.textContent = done >= translatable.length && translatable.length > 0
      ? '本页已译 ✓'
      : '翻译当前页';
  }

  function renderPdfBlockInner(el, block) {
    el.replaceChildren();
    const tr = pdfTranslations[block.hash];

    if (block.translatable) {
      const actBtn = document.createElement('button');
      actBtn.type = 'button';
      actBtn.className = 'doc-block-btn';
      actBtn.textContent = tr ? '↻' : 'Translate';
      actBtn.title = tr ? 'Re-translate this block' : 'Translate this block';
      actBtn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        translateSinglePdfBlock(block, Boolean(tr));
      });
      el.append(actBtn);
    }

    const wrap = document.createElement('div');
    wrap.className = `doc-block-content doc-kind-${block.kind}${block.kind === 'heading' ? ` doc-h${Math.min(6, Math.max(1, block.level || 2))}` : ''}`;

    if (tr && Array.isArray(tr.segments) && tr.segments.length > 0) {
      tr.segments.forEach((seg, idx) => {
        const sent = document.createElement('div');
        sent.className = 'doc-sent';
        if (pdfDisplayMode !== 'translation') {
          const srcDiv = document.createElement('div');
          srcDiv.className = 'doc-src-line';
          if (idx === 0 && block.prefix && block.kind === 'list_item') {
            const pre = document.createElement('span');
            pre.className = 'bi-prefix';
            pre.textContent = block.prefix;
            srcDiv.append(pre);
          }
          appendClickableText(srcDiv, seg.source);
          sent.append(srcDiv);
        }
        if (pdfDisplayMode !== 'original' && seg.translation) {
          const zhDiv = document.createElement('div');
          zhDiv.className = 'doc-zh-line';
          if (pdfDisplayMode === 'translation' && idx === 0 && block.prefix && block.kind === 'list_item') {
            const pre = document.createElement('span');
            pre.className = 'bi-prefix';
            pre.textContent = block.prefix;
            zhDiv.append(pre);
          }
          zhDiv.append(document.createTextNode(seg.translation));
          sent.append(zhDiv);
        }
        wrap.append(sent);
      });
    } else {
      const srcDiv = document.createElement('div');
      srcDiv.className = 'doc-src-line';
      if (block.prefix && block.kind === 'list_item') {
        const pre = document.createElement('span');
        pre.className = 'bi-prefix';
        pre.textContent = block.prefix;
        srcDiv.append(pre);
      }
      appendClickableText(srcDiv, block.text);
      wrap.append(srcDiv);
    }
    el.append(wrap);
  }

  function renderCurrentPageBilingual() {
    pdfBiList.replaceChildren();
    const blocks = pdfPageBlocks.get(pdfPageNum) || [];
    if (blocks.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'ws-error-box';
      const msg = document.createElement('div');
      msg.textContent = 'No selectable text layer on this PDF page (scanned image). Send this page to Photo Translate for OCR.';
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'btn-sm btn-primary';
      btn.textContent = 'Send Page to Photo Translate';
      btn.addEventListener('click', sendCurrentCanvasToPhoto);
      empty.append(msg, btn);
      pdfBiList.append(empty);
      pdfPageStatus.textContent = `Page ${pdfPageNum}: 0 text blocks`;
      updateProgress();
      return;
    }

    for (const block of blocks) {
      const el = document.createElement('div');
      el.className = `doc-block doc-wrap-${block.kind}`;
      el.dataset.pdfBlockId = String(block.id);
      renderPdfBlockInner(el, block);
      pdfBiList.append(el);
    }
    pdfPageStatus.textContent = `Page ${pdfPageNum} · ${blocks.length} blocks`;
    updateProgress();
  }

  function renderSelectableTextLayer(textContent, viewport) {
    pdfTextLayer.replaceChildren();
    pdfTextLayer.style.width = `${viewport.width}px`;
    pdfTextLayer.style.height = `${viewport.height}px`;
    if (!pdfjsLib || !textContent?.items?.length) return;

    const Util = pdfjsLib.Util;
    const frag = document.createDocumentFragment();
    for (const item of textContent.items) {
      if (!item.str || !item.str.trim()) continue;
      const tx = Util.transform(viewport.transform, item.transform);
      const fontHeight = Math.hypot(tx[2], tx[3]) || Math.hypot(tx[0], tx[1]) || 12;
      const span = document.createElement('span');
      span.className = 'pdf-text-span';
      span.textContent = item.str;
      span.style.left = `${tx[4]}px`;
      span.style.top = `${tx[5] - fontHeight * 0.85}px`;
      span.style.fontSize = `${fontHeight}px`;
      if (item.width > 0) {
        span.style.width = `${item.width * viewport.scale}px`;
      }
      frag.append(span);
    }
    pdfTextLayer.append(frag);
  }

  async function renderCurrentPage(allowAutoTranslate = true) {
    if (!pdfDoc || !pdfMeta) return;
    const gen = ++renderGeneration;
    pdfPageInput.value = String(pdfPageNum);
    pdfPrevBtn.disabled = pdfPageNum <= 1;
    pdfNextBtn.disabled = pdfPageNum >= pdfTotalPages;
    pdfPageStatus.textContent = `Loading page ${pdfPageNum}…`;

    try {
      if (activeRenderTask) {
        try { activeRenderTask.cancel(); } catch (_) {}
        activeRenderTask = null;
      }
      const page = await pdfDoc.getPage(pdfPageNum);
      if (gen !== renderGeneration) return;

      const baseVp = page.getViewport({ scale: 1.0 });
      if (pdfFitWidth) {
        const availW = Math.max(320, (pdfCanvasPane.clientWidth || 540) - 32);
        pdfScale = Math.min(2.2, Math.max(0.6, availW / baseVp.width));
      }
      pdfZoomLabel.textContent = `${Math.round(pdfScale * 100)}%`;

      const viewport = page.getViewport({ scale: pdfScale });
      const isMobile = document.body.classList.contains('is-mobile');
      const dpr = Math.min(window.devicePixelRatio || 1, isMobile ? 1.75 : 2.5);
      pdfCanvas.width = Math.floor(viewport.width * dpr);
      pdfCanvas.height = Math.floor(viewport.height * dpr);
      pdfCanvas.style.width = `${viewport.width}px`;
      pdfCanvas.style.height = `${viewport.height}px`;
      pdfCanvasStage.style.width = `${viewport.width}px`;
      pdfCanvasStage.style.height = `${viewport.height}px`;

      const ctx = pdfCanvas.getContext('2d');
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      activeRenderTask = page.render({ canvasContext: ctx, viewport });
      const textContentPromise = page.getTextContent();
      await activeRenderTask.promise;
      activeRenderTask = null;
      const textContent = await textContentPromise;
      if (gen !== renderGeneration) return;

      renderSelectableTextLayer(textContent, viewport);

      // Reconstruct reading-order blocks via Rust (caches per page in memory)
      if (!pdfPageBlocks.has(pdfPageNum)) {
        const rawItems = [];
        for (const item of textContent.items || []) {
          if (!item.str || !item.str.trim()) continue;
          const tr = item.transform || [1, 0, 0, 1, 0, 0];
          const fontH = Math.abs(item.height || Math.hypot(tr[2], tr[3]) || 11);
          const x = tr[4];
          // Convert PDF bottom-left origin to top-left origin in page points
          const yTop = Math.max(0, baseVp.height - tr[5] - fontH);
          rawItems.push({
            text: item.str,
            x,
            y: yTop,
            width: Math.max(0, item.width || 0),
            height: fontH,
          });
        }
        const blocks = await invoke('reconstruct_pdf_page', {
          items: rawItems,
          pageWidth: baseVp.width,
          pageHeight: baseVp.height,
          pageNum: pdfPageNum,
        });
        if (gen !== renderGeneration) return;
        pdfPageBlocks.set(pdfPageNum, blocks);
      }

      renderCurrentPageBilingual();
      pdfCanvasPane.scrollTop = 0;
      pdfBiPane.scrollTop = 0;

      if (allowAutoTranslate && pdfAutoPageCb.checked) {
        translateCurrentPageBlocks();
      }
    } catch (e) {
      if (String(e?.name || '') === 'RenderingCancelledException') return;
      showErr(`PDF render error (page ${pdfPageNum}): ${e}`);
    }
  }

  async function translateSinglePdfBlock(block, bypassCache = false) {
    if (!pdfMeta || !block.translatable) return { ok: true };
    const blockEl = pdfBiList.querySelector(`[data-pdf-block-id="${block.id}"]`);
    if (blockEl) blockEl.classList.add('translating');
    try {
      const res = await invoke('translate_document_block', {
        docHash: pdfMeta.doc_hash,
        block,
        bypassCache,
        targetLang: window.__hyPhotoDoc?.getDocTargetLang?.() || null,
      });
      if (res.status === 'ok' && res.result) {
        pdfTranslations[block.hash] = res.result;
        if (blockEl) renderPdfBlockInner(blockEl, block);
        updateProgress();
        showErr('');
        return { ok: true };
      }
      if (res.status === 'skipped') return { ok: true };
      const msg = res.message || `Translation failed: ${res.status}`;
      showErr(msg);
      const fatal = ['provider_disabled', 'not_configured', 'offline_unavailable'].includes(res.status);
      return { ok: false, fatal, message: msg };
    } catch (e) {
      const msg = String(e);
      showErr(msg);
      return { ok: false, fatal: false, message: msg };
    } finally {
      if (blockEl) blockEl.classList.remove('translating');
    }
  }

  async function translateCurrentPageBlocks() {
    if (!pdfMeta || pdfTranslating) return;
    const blocks = pdfPageBlocks.get(pdfPageNum) || [];
    const pending = blocks.filter((b) => b.translatable && !pdfTranslations[b.hash]);
    if (pending.length === 0) return;

    pdfTranslating = true;
    pdfCancelFlag = false;
    showErr('');
    pdfTranslatePageBtn.disabled = true;
    pdfStopBtn.classList.remove('hidden');

    const CONCURRENCY = 2;
    let cursor = 0;
    const targetPage = pdfPageNum;

    async function worker() {
      while (!pdfCancelFlag && pdfPageNum === targetPage) {
        const idx = cursor++;
        if (idx >= pending.length) break;
        const outcome = await translateSinglePdfBlock(pending[idx], false);
        if (!outcome.ok && outcome.fatal) {
          pdfCancelFlag = true;
          break;
        }
      }
    }

    await Promise.all(Array.from({ length: Math.min(CONCURRENCY, pending.length) }, () => worker()));

    pdfTranslating = false;
    pdfStopBtn.classList.add('hidden');
    updateProgress();
  }

  function sendCurrentCanvasToPhoto() {
    if (!pdfCanvas || pdfCanvas.width === 0) return;
    try {
      const dataUrl = pdfCanvas.toDataURL('image/jpeg', 0.86);
      window.__hyPhotoDoc?.openPhotoFromDataUrl?.(
        dataUrl,
        `${pdfMeta?.title || 'PDF'} · Page ${pdfPageNum} (captured)`
      );
    } catch (e) {
      showErr(`Failed to capture PDF page: ${e}`);
    }
  }

  pdfSendPhotoBtn.addEventListener('click', sendCurrentCanvasToPhoto);
  pdfTranslatePageBtn.addEventListener('click', translateCurrentPageBlocks);
  pdfStopBtn.addEventListener('click', () => {
    pdfCancelFlag = true;
    pdfStopBtn.classList.add('hidden');
  });

  function goToPage(num) {
    if (!pdfDoc) return;
    const clamped = Math.min(pdfTotalPages, Math.max(1, Math.floor(num)));
    if (clamped === pdfPageNum) {
      pdfPageInput.value = String(pdfPageNum);
      return;
    }
    pdfCancelFlag = true;
    pdfPageNum = clamped;
    renderCurrentPage(true);
  }

  pdfPrevBtn.addEventListener('click', () => goToPage(pdfPageNum - 1));
  pdfNextBtn.addEventListener('click', () => goToPage(pdfPageNum + 1));
  pdfPageInput.addEventListener('change', () => goToPage(Number(pdfPageInput.value) || 1));
  pdfPageInput.addEventListener('keydown', (ev) => {
    if (ev.key === 'Enter') goToPage(Number(pdfPageInput.value) || 1);
  });

  pdfZoomOutBtn.addEventListener('click', () => {
    if (!pdfDoc) return;
    pdfFitWidth = false;
    pdfScale = Math.max(0.5, Math.round((pdfScale - 0.15) * 100) / 100);
    renderCurrentPage(false);
  });
  pdfZoomInBtn.addEventListener('click', () => {
    if (!pdfDoc) return;
    pdfFitWidth = false;
    pdfScale = Math.min(2.6, Math.round((pdfScale + 0.15) * 100) / 100);
    renderCurrentPage(false);
  });
  pdfZoomFitBtn.addEventListener('click', () => {
    if (!pdfDoc) return;
    pdfFitWidth = true;
    renderCurrentPage(false);
  });

  // Keyboard arrow page turn when reading a PDF
  document.addEventListener('keydown', (ev) => {
    if (!pdfDoc || !window.__hyPhotoDoc?.isDocWorkspaceActive?.()) return;
    const tag = (ev.target?.tagName || '').toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select') return;
    if (ev.metaKey || ev.ctrlKey || ev.altKey) return;
    if (ev.key === 'ArrowLeft') {
      ev.preventDefault();
      goToPage(pdfPageNum - 1);
    } else if (ev.key === 'ArrowRight') {
      ev.preventDefault();
      goToPage(pdfPageNum + 1);
    }
  });

  async function mountPdf(meta, pdfSource) {
    showErr('');
    pdfCancelFlag = true;
    pdfTranslating = false;
    pdfStopBtn.classList.add('hidden');
    if (pdfDoc) {
      try { await pdfDoc.destroy(); } catch (_) {}
      pdfDoc = null;
    }

    pdfMeta = meta;
    pdfTranslations = Object.assign({}, meta.cached_translations || {});
    pdfPageBlocks = new Map();
    pdfPageNum = 1;
    pdfFitWidth = true;

    docMetaBar.classList.remove('hidden');
    docTitleEl.textContent = meta.title;
    docFormatPill.textContent = 'PDF';
    docProgressText.textContent = 'Opening PDF…';
    pdfShell.classList.remove('hidden');

    const lib = await ensurePdfJs();
    const cMapUrl = new URL('./vendor/pdfjs/cmaps/', window.location.href).href;
    const standardFontDataUrl = new URL('./vendor/pdfjs/standard_fonts/', window.location.href).href;
    const task = lib.getDocument(Object.assign({}, pdfSource, {
      cMapUrl,
      cMapPacked: true,
      standardFontDataUrl,
    }));
    pdfDoc = await task.promise;
    pdfTotalPages = pdfDoc.numPages || 1;
    pdfPageInput.max = String(pdfTotalPages);
    pdfPageTotal.textContent = `/ ${pdfTotalPages}`;
    await renderCurrentPage(false);
  }

  async function openFromPath(path) {
    try {
      const meta = await invoke('load_pdf_document', {
        path,
        targetLang: window.__hyPhotoDoc?.getDocTargetLang?.() || null,
      });
      const raw = await invoke('get_active_pdf_bytes', { docHash: meta.doc_hash });
      const u8 = raw instanceof Uint8Array
        ? raw
        : (raw instanceof ArrayBuffer ? new Uint8Array(raw) : new Uint8Array(raw));
      await mountPdf(meta, { data: u8 });
    } catch (e) {
      showErr(`Open PDF failed: ${e}`);
    }
  }

  async function openFromFile(file) {
    try {
      const buf = await file.arrayBuffer();
      const u8 = new Uint8Array(buf);
      const docHash = fnv1a64HexBytes(u8);
      const cached = await invoke('hydrate_pdf_cache', {
        docHash,
        targetLang: window.__hyPhotoDoc?.getDocTargetLang?.() || null,
      }).catch(() => ({}));
      const meta = {
        title: file.name || 'Untitled.pdf',
        doc_hash: docHash,
        byte_len: u8.length,
        cached_translations: cached || {},
      };
      await mountPdf(meta, { data: u8 });
    } catch (e) {
      showErr(`Open PDF failed: ${e}`);
    }
  }

  function close() {
    pdfCancelFlag = true;
    pdfTranslating = false;
    pdfStopBtn.classList.add('hidden');
    if (pdfDoc) {
      try { pdfDoc.destroy(); } catch (_) {}
      pdfDoc = null;
    }
    pdfMeta = null;
    pdfPageBlocks = new Map();
    pdfTranslations = {};
    pdfShell.classList.add('hidden');
  }

  function getExportPayload() {
    if (!pdfMeta) return null;
    const pageNums = [...pdfPageBlocks.keys()].sort((a, b) => a - b);
    const blocks = [];
    for (const p of pageNums) {
      blocks.push({
        id: blocks.length,
        kind: 'heading',
        level: 2,
        prefix: '',
        lang: '',
        text: `Page ${p}`,
        rows: [],
        translatable: false,
        hash: `page_marker_${p}`,
      });
      for (const b of pdfPageBlocks.get(p) || []) {
        blocks.push(b);
      }
    }
    return { title: pdfMeta.title, blocks, translations: pdfTranslations };
  }

  window.__hyPdfReader = {
    isActive: () => Boolean(pdfDoc && pdfMeta),
    openFromPath,
    openFromFile,
    close,
    updateProgress,
    getExportPayload,
    setDisplayMode: (mode) => {
      pdfDisplayMode = mode;
      if (pdfDoc) renderCurrentPageBilingual();
    },
    clearCache: async () => {
      if (!pdfMeta) return;
      try {
        await invoke('clear_document_cache', { docHash: pdfMeta.doc_hash });
        pdfTranslations = {};
        renderCurrentPageBilingual();
        showErr('');
      } catch (e) {
        showErr(`Clear cache failed: ${e}`);
      }
    },
    onTranslationSettingsChanged: async () => {
      if (!pdfMeta) return;
      try {
        const cached = await invoke('hydrate_pdf_cache', {
          docHash: pdfMeta.doc_hash,
          targetLang: window.__hyPhotoDoc?.getDocTargetLang?.() || null,
        });
        pdfTranslations = Object.assign({}, cached || {});
        renderCurrentPageBilingual();
      } catch (_) {}
    },
  };
})();
