// Phase A: Photo Translate (Native OCR / VLM) & Document Import Translate (.md / .txt / .html)
// Photo upload/capture or engine switch acts as the explicit user trigger; zero innerHTML anywhere.

(function initPhotoDocWorkspaces() {
  const ui = window.__hyUi;
  if (!ui) return;

  const { invoke, copyText, appendClickableText, hidePopover, openSettings } = ui;

  // Workspace containers & navigation buttons
  const dictView = document.getElementById('dict-view');
  const photoView = document.getElementById('photo-view');
  const docView = document.getElementById('doc-view');
  const settingsModal = document.getElementById('settings-modal');
  const photoOpenBtn = document.getElementById('photo-open');
  const docOpenBtn = document.getElementById('doc-open');
  const photoBackBtn = document.getElementById('photo-back');
  const docBackBtn = document.getElementById('doc-back');

  // Photo Translate DOM
  const photoGrid = document.getElementById('photo-grid');
  const photoEngineBadge = document.getElementById('photo-engine-badge');
  const photoEngineSel = document.getElementById('photo-engine');
  const photoProfileField = document.getElementById('photo-profile-field');
  const photoProfileSel = document.getElementById('photo-profile');
  const photoLangSel = document.getElementById('photo-lang');
  const photoKeyBanner = document.getElementById('photo-key-banner');
  const photoOutputPane = document.getElementById('photo-output-pane');
  const photoDropzone = document.getElementById('photo-dropzone');
  const photoFileInput = document.getElementById('photo-file-input');
  const photoCameraInput = document.getElementById('photo-camera-input');
  const photoEmpty = document.getElementById('photo-empty');
  const photoEmptyTitle = document.getElementById('photo-empty-title');
  const docEmptyTitle = document.getElementById('doc-empty-title');
  const photoPickBtn = document.getElementById('photo-pick-btn');
  const photoCameraBtn = document.getElementById('photo-camera-btn');
  const photoStage = document.getElementById('photo-stage');
  const photoPreview = document.getElementById('photo-preview');
  const photoOverlayLayer = document.getElementById('photo-overlay-layer');
  const photoOverlayToggle = document.getElementById('photo-overlay-toggle');
  const photoMetaBar = document.getElementById('photo-meta-bar');
  const photoMetaText = document.getElementById('photo-meta-text');
  const photoReplaceBtn = document.getElementById('photo-replace-btn');
  const photoClearBtn = document.getElementById('photo-clear-btn');
  const photoModeToggle = document.getElementById('photo-mode-toggle');
  const photoCopySrcBtn = document.getElementById('photo-copy-src');
  const photoCopyBiBtn = document.getElementById('photo-copy-bi');
  const photoStatus = document.getElementById('photo-status');
  const photoRunBtn = document.getElementById('photo-run-btn');
  const photoStopBtn = document.getElementById('photo-stop-btn');
  const photoOutput = document.getElementById('photo-output');
  const photoFoot = document.getElementById('photo-foot');

  // Document Translate DOM
  const docActiveControls = document.getElementById('doc-active-controls');
  const docFileInput = document.getElementById('doc-file-input');
  const docImportBtn = document.getElementById('doc-import-btn');
  const docLangSel = document.getElementById('doc-lang');
  const docEmptyImportBtn = document.getElementById('doc-empty-import-btn');
  const docModeToggle = document.getElementById('doc-mode-toggle');
  const docTranslateAllBtn = document.getElementById('doc-translate-all');
  const docStopBtn = document.getElementById('doc-stop');
  const docMetaBar = document.getElementById('doc-meta-bar');
  const docTitleEl = document.getElementById('doc-title');
  const docFormatPill = document.getElementById('doc-format-pill');
  const docProgressText = document.getElementById('doc-progress-text');
  const docClearCacheBtn = document.getElementById('doc-clear-cache');
  const docExportMdBtn = document.getElementById('doc-export-md');
  const docExportHtmlBtn = document.getElementById('doc-export-html');
  const docProgressWrap = document.getElementById('doc-progress-wrap');
  const docProgressFill = document.getElementById('doc-progress-fill');
  const docErrorBar = document.getElementById('doc-error-bar');
  const docErrorText = document.getElementById('doc-error-text');
  const docOpenTrSettingsBtn = document.getElementById('doc-open-tr-settings');
  const docDropzone = document.getElementById('doc-dropzone');
  const docReader = document.getElementById('doc-reader');

  let activeWorkspace = 'dict'; // 'dict' | 'photo' | 'doc'

  function clearDragHighlights() {
    photoDropzone.classList.remove('drag-over');
    docDropzone.classList.remove('drag-over');
    docView.classList.remove('drag-over');
  }

  function setWorkspace(name, fromPopstate = false) {
    const prev = activeWorkspace;
    activeWorkspace = name;
    if (name !== 'dict') {
      window.__hyVoice?.hideWorkspace?.();
    }
    clearDragHighlights();
    hidePopover();
    ui.setHeaderCollapsed?.(false);
    document.body.classList.toggle('workspace-active', name !== 'dict');
    dictView.classList.toggle('hidden', name !== 'dict');
    photoView.classList.toggle('hidden', name !== 'photo');
    docView.classList.toggle('hidden', name !== 'doc');

    photoOpenBtn.classList.toggle('active', name === 'photo');
    photoOpenBtn.setAttribute('aria-pressed', name === 'photo' ? 'true' : 'false');
    docOpenBtn.classList.toggle('active', name === 'doc');
    docOpenBtn.setAttribute('aria-pressed', name === 'doc' ? 'true' : 'false');

    // Push a lightweight history entry on mobile so Android Back returns from Photo/Doc to Dictionary
    if (!fromPopstate && isMobilePlatform && prev === 'dict' && name !== 'dict') {
      try {
        if (window.history?.state?.hyLayer !== name) {
          window.history.pushState({ hyLayer: name }, '');
        }
      } catch (_) {}
    }
  }

  photoOpenBtn.addEventListener('click', () => {
    setWorkspace(activeWorkspace === 'photo' ? 'dict' : 'photo');
  });
  docOpenBtn.addEventListener('click', () => {
    setWorkspace(activeWorkspace === 'doc' ? 'dict' : 'doc');
  });
  photoBackBtn.addEventListener('click', () => setWorkspace('dict'));
  docBackBtn.addEventListener('click', () => setWorkspace('dict'));

  // =========================================================================
  // 1. PHOTO TRANSLATE (Native OCR / VLM)
  // =========================================================================
  let photoDataUrl = '';
  let photoRes = null;
  let photoOcrRes = null;
  let pendingPhotoTranslation = null;
  let photoDisplayMode = localStorage.getItem('hy_photo_mode') || 'bilingual';
  let photoReqId = 0;
  let lastSyncedVlmSig = null;
  let isMobilePlatform = false;
  let platformOs = '';
  let hasNativeOcr = false;
  let showPhotoOverlay = true;

  let nativeOcrLabel = 'Offline Native OCR';

  function isUsingNativePhotoOcr() {
    return hasNativeOcr && photoEngineSel.value === 'apple-vision';
  }

  function photoVlmProfileSig(cfg, profileId) {
    const p = (cfg?.profiles || []).find((item) => item.id === profileId);
    if (!p) return '';
    return `${p.id}|${p.base_url || ''}|${p.model || ''}|${p.has_api_key ? '1' : '0'}`;
  }

  function syncPhotoOutputVisibility() {
    const hasOutput = Boolean(photoDataUrl || photoRes || (photoStatus.textContent || '').trim());
    photoOutputPane?.classList.toggle('hidden', !hasOutput);
    photoGrid?.classList.toggle('photo-grid-idle', !hasOutput);
  }

  function renderPhotoIdleGuidance() {
    if (photoKeyBanner) {
      photoKeyBanner.replaceChildren();
      const isNative = isUsingNativePhotoOcr();
      const cfg = ui.getAiConfig?.();
      const activeProf = (cfg?.profiles || []).find((p) => p.id === (photoProfileSel.value || cfg?.active_profile_id));
      const isLocalUrl = (u) => /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]|0\.0\.0\.0|192\.168\.|10\.)/i.test((u || '').trim());
      const needsKey = !isNative && activeProf && !activeProf.has_api_key && !isLocalUrl(activeProf.base_url);
      if (needsKey) {
        const warn = document.createElement('span');
        warn.className = 'status-pill warn';
        warn.textContent = `${activeProf.name} needs key`;
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'btn-sm btn-primary';
        btn.textContent = 'Set Key';
        btn.addEventListener('click', () => openSettings('ai'));
        photoKeyBanner.append(warn, btn);
        photoKeyBanner.classList.remove('hidden');
      } else {
        photoKeyBanner.classList.add('hidden');
      }
    }
    syncPhotoOutputVisibility();
  }

  function syncPhotoEngineControls() {
    const isNative = isUsingNativePhotoOcr();
    photoProfileSel.classList.toggle('hidden', isNative);
    photoProfileField?.classList.toggle('hidden', isNative);
    photoEngineBadge.textContent = isNative ? 'Offline OCR' : 'Vision AI';
    renderPhotoIdleGuidance();
  }

  function syncPlatformInfo(info) {
    if (!info) return;
    isMobilePlatform = Boolean(info.is_mobile);
    platformOs = info.os || '';
    hasNativeOcr = Boolean(info.has_native_ocr);
    if (isMobilePlatform) {
      if (photoEmptyTitle) photoEmptyTitle.textContent = 'Choose or take a photo';
      if (docEmptyTitle) docEmptyTitle.textContent = 'Choose a document';
      // MIUI / Android SAF often grays out .md files when strict MIME accept filters are set;
      // openDocumentFromFileObject still validates extensions safely.
      if (info && info.os === 'android' && docFileInput) {
        docFileInput.removeAttribute('accept');
      }
    }
    if (info && info.native_ocr_label) {
      nativeOcrLabel = info.native_ocr_label;
    }
    const nativeOpt = photoEngineSel.querySelector('option[value="apple-vision"]');
    if (nativeOpt) {
      nativeOpt.disabled = !hasNativeOcr;
      nativeOpt.hidden = !hasNativeOcr;
      if (hasNativeOcr && info.native_ocr_label) {
        nativeOpt.textContent = info.native_ocr_label;
      }
    }
    const saved = localStorage.getItem('hy_photo_engine');
    if (hasNativeOcr) {
      photoEngineSel.value = saved === 'vlm' ? 'vlm' : 'apple-vision';
    } else {
      photoEngineSel.value = 'vlm';
    }
    syncPhotoEngineControls();
  }

  photoEngineSel.addEventListener('change', () => {
    localStorage.setItem('hy_photo_engine', photoEngineSel.value);
    syncPhotoEngineControls();
    photoOcrRes = null;
    pendingPhotoTranslation = null;
    if (photoDataUrl) runPhotoTranslate();
  });
  photoProfileSel.addEventListener('change', () => {
    lastSyncedVlmSig = photoVlmProfileSig(ui.getAiConfig(), photoProfileSel.value);
    renderPhotoIdleGuidance();
    if (photoDataUrl && !isUsingNativePhotoOcr()) runPhotoTranslate();
  });
  photoLangSel.addEventListener('change', () => {
    localStorage.setItem('hy_photo_target_lang', photoLangSel.value || 'auto');
    if (photoDataUrl) runPhotoTranslate();
  });
  const savedPhotoLang = localStorage.getItem('hy_photo_target_lang');
  if (savedPhotoLang && ['auto', 'zh', 'en', 'ru'].includes(savedPhotoLang)) {
    photoLangSel.value = savedPhotoLang;
  }
  syncPhotoEngineControls();

  photoOverlayToggle.addEventListener('click', () => {
    showPhotoOverlay = !showPhotoOverlay;
    photoOverlayToggle.setAttribute('aria-pressed', showPhotoOverlay ? 'true' : 'false');
    photoOverlayToggle.textContent = showPhotoOverlay ? 'Overlay: ON' : 'Overlay: OFF';
    photoOverlayLayer.classList.toggle('hidden', !showPhotoOverlay || photoOverlayLayer.childElementCount === 0);
  });

  function syncAiProfiles(cfg) {
    const config = cfg || ui.getAiConfig();
    if (!config || !Array.isArray(config.profiles)) return;
    const prevSig = lastSyncedVlmSig;
    const prev = photoProfileSel.value;
    photoProfileSel.replaceChildren();
    for (const p of config.profiles) {
      const opt = document.createElement('option');
      opt.value = p.id;
      opt.textContent = p.model ? `${p.name} · ${p.model}` : p.name;
      photoProfileSel.append(opt);
    }
    if (prev && config.profiles.some((p) => p.id === prev)) {
      photoProfileSel.value = prev;
    } else if (config.active_profile_id) {
      photoProfileSel.value = config.active_profile_id;
    }
    const nextSig = photoVlmProfileSig(config, photoProfileSel.value);
    lastSyncedVlmSig = nextSig;
    renderPhotoIdleGuidance();
    if (
      prevSig !== null &&
      nextSig !== prevSig &&
      activeWorkspace === 'photo' &&
      photoDataUrl &&
      !isUsingNativePhotoOcr()
    ) {
      runPhotoTranslate();
    }
  }

  function syncPhotoModeButtons() {
    photoModeToggle.querySelectorAll('.tr-seg-btn').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.photoMode === photoDisplayMode);
    });
  }

  photoModeToggle.addEventListener('click', (ev) => {
    const btn = ev.target.closest('.tr-seg-btn');
    if (!btn) return;
    photoDisplayMode = btn.dataset.photoMode || 'bilingual';
    localStorage.setItem('hy_photo_mode', photoDisplayMode);
    syncPhotoModeButtons();
    renderPhotoResult();
  });
  syncPhotoModeButtons();

  function formatBytes(n) {
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
    return `${(n / (1024 * 1024)).toFixed(2)} MB`;
  }

  function compressImageFile(file) {
    return new Promise((resolve, reject) => {
      if (!file || !file.type.startsWith('image/')) {
        reject(new Error('Please select a JPEG, PNG, or WebP image.'));
        return;
      }
      if (file.type === 'image/svg+xml') {
        reject(new Error('SVG images are not supported for photo translation.'));
        return;
      }
      const reader = new FileReader();
      reader.onerror = () => reject(new Error('Failed to read image file.'));
      reader.onload = () => {
        const img = new Image();
        img.onerror = () => reject(new Error('Invalid or corrupted image file.'));
        img.onload = () => {
          const MAX_DIM = 1600;
          let w = img.naturalWidth || img.width;
          let h = img.naturalHeight || img.height;
          if (!w || !h) {
            reject(new Error('Image has zero dimensions.'));
            return;
          }
          if (w > MAX_DIM || h > MAX_DIM) {
            const scale = MAX_DIM / Math.max(w, h);
            w = Math.max(1, Math.round(w * scale));
            h = Math.max(1, Math.round(h * scale));
          }
          const canvas = document.createElement('canvas');
          canvas.width = w;
          canvas.height = h;
          const ctx = canvas.getContext('2d');
          ctx.fillStyle = '#ffffff';
          ctx.fillRect(0, 0, w, h);
          ctx.drawImage(img, 0, 0, w, h);
          let dataUrl = canvas.toDataURL('image/jpeg', 0.85);
          if (dataUrl.length > 2.5 * 1024 * 1024) {
            dataUrl = canvas.toDataURL('image/jpeg', 0.72);
          }
          const approxBytes = Math.round((dataUrl.length - 'data:image/jpeg;base64,'.length) * 0.75);
          resolve({ dataUrl, width: w, height: h, bytes: approxBytes });
        };
        img.src = String(reader.result || '');
      };
      reader.readAsDataURL(file);
    });
  }

  async function loadPhotoDataUrlDirectly(dataUrl, label) {
    photoReqId += 1;
    photoDataUrl = dataUrl;
    photoRes = null;
    photoOcrRes = null;
    pendingPhotoTranslation = null;
    photoPreview.src = dataUrl;
    photoStage.classList.remove('hidden');
    photoOverlayLayer.replaceChildren();
    photoOverlayLayer.classList.add('hidden');
    photoOverlayToggle.classList.add('hidden');
    photoEmpty.classList.add('hidden');
    photoMetaBar.classList.remove('hidden');
    photoMetaText.textContent = label || 'Captured page image';
    photoCopySrcBtn.disabled = true;
    photoCopyBiBtn.disabled = true;
    photoOutput.replaceChildren();
    photoFoot.classList.add('hidden');
    photoStatus.textContent = 'Image ready. Select Recognize & Translate to continue.';
    photoRunBtn.textContent = 'Recognize & Translate';
    photoRunBtn.classList.remove('hidden');
    photoStopBtn.classList.add('hidden');
    syncPhotoOutputVisibility();
    setWorkspace('photo');
  }

  function inferImageMime(filename) {
    const name = String(filename || '');
    const dot = name.lastIndexOf('.');
    const ext = dot >= 0 ? name.slice(dot + 1).toLowerCase() : '';
    switch (ext) {
      case 'jpg':
      case 'jpeg':
        return 'image/jpeg';
      case 'png':
        return 'image/png';
      case 'webp':
        return 'image/webp';
      case 'gif':
        return 'image/gif';
      case 'bmp':
        return 'image/bmp';
      case 'tif':
      case 'tiff':
        return 'image/tiff';
      case 'heic':
        return 'image/heic';
      case 'heif':
        return 'image/heif';
      default:
        return '';
    }
  }

  async function loadPhotoFromPath(picked) {
    if (!picked) return;
    const loadId = photoReqId + 1;
    try {
      const name = String(picked).split(/[\\/]/).pop() || 'photo.png';
      const mime = inferImageMime(name);
      if (!mime) {
        photoStatus.textContent = /\.svg$/i.test(name)
          ? 'SVG images are not supported for photo translation.'
          : 'Please select a JPEG, PNG, or WebP image.';
        syncPhotoOutputVisibility();
        return;
      }
      photoStatus.textContent = 'Preparing image locally…';
      syncPhotoOutputVisibility();
      const raw = await invoke('load_local_photo_bytes', { path: picked });
      const u8 = raw instanceof Uint8Array
        ? raw
        : (raw instanceof ArrayBuffer ? new Uint8Array(raw) : new Uint8Array(raw));
      const file = new File([u8], name, { type: mime });
      await loadPhotoFile(file);
    } catch (e) {
      if (loadId > photoReqId) {
        photoStatus.textContent = String(e?.message || e);
      }
    }
  }

  async function loadPhotoFile(file) {
    const loadId = ++photoReqId;
    try {
      photoStatus.textContent = 'Preparing image locally…';
      const prepared = await compressImageFile(file);
      if (loadId !== photoReqId) return;
      photoDataUrl = prepared.dataUrl;
      photoRes = null;
      photoOcrRes = null;
      pendingPhotoTranslation = null;
      photoPreview.src = photoDataUrl;
      photoStage.classList.remove('hidden');
      photoOverlayLayer.replaceChildren();
      photoOverlayLayer.classList.add('hidden');
      photoOverlayToggle.classList.add('hidden');
      photoEmpty.classList.add('hidden');
      photoMetaBar.classList.remove('hidden');
      photoMetaText.textContent = `${prepared.width}×${prepared.height} · ${formatBytes(prepared.bytes)} JPEG`;
      photoCopySrcBtn.disabled = true;
      photoCopyBiBtn.disabled = true;
      photoOutput.replaceChildren();
      photoFoot.classList.add('hidden');
      photoStatus.textContent = 'Image ready. Select Recognize & Translate to continue.';
      photoRunBtn.textContent = 'Recognize & Translate';
      photoRunBtn.classList.remove('hidden');
      photoStopBtn.classList.add('hidden');
      syncPhotoOutputVisibility();
    } catch (e) {
      if (loadId !== photoReqId) return;
      photoStatus.textContent = String(e.message || e);
      syncPhotoOutputVisibility();
    }
  }

  function clearPhoto() {
    photoReqId += 1;
    photoDataUrl = '';
    photoRes = null;
    photoOcrRes = null;
    pendingPhotoTranslation = null;
    photoRunBtn.classList.add('hidden');
    photoStopBtn.classList.add('hidden');
    photoFileInput.value = '';
    if (photoCameraInput) photoCameraInput.value = '';
    photoPreview.removeAttribute('src');
    photoStage.classList.add('hidden');
    photoOverlayLayer.replaceChildren();
    photoOverlayLayer.classList.add('hidden');
    photoOverlayToggle.classList.add('hidden');
    photoEmpty.classList.remove('hidden');
    photoMetaBar.classList.add('hidden');
    photoCopySrcBtn.disabled = true;
    photoCopyBiBtn.disabled = true;
    photoOutput.replaceChildren();
    photoFoot.classList.add('hidden');
    photoStatus.textContent = '';
    renderPhotoIdleGuidance();
  }

  photoPickBtn.addEventListener('click', () => photoFileInput.click());
  if (photoCameraBtn && photoCameraInput) {
    photoCameraBtn.addEventListener('click', () => photoCameraInput.click());
    photoCameraInput.addEventListener('change', () => {
      const f = photoCameraInput.files?.[0];
      photoCameraInput.value = '';
      if (f) loadPhotoFile(f);
    });
  }
  photoReplaceBtn.addEventListener('click', () => photoFileInput.click());
  photoClearBtn.addEventListener('click', clearPhoto);
  photoFileInput.addEventListener('change', () => {
    const f = photoFileInput.files?.[0];
    photoFileInput.value = '';
    if (f) loadPhotoFile(f);
  });

  // Drag & Drop image (HTML5 fallback for browser/dev mode)
  ['dragenter', 'dragover'].forEach((evt) => {
    photoDropzone.addEventListener(evt, (ev) => {
      ev.preventDefault();
      photoDropzone.classList.add('drag-over');
    });
  });
  photoDropzone.addEventListener('dragleave', (ev) => {
    ev.preventDefault();
    if (!ev.relatedTarget || !photoDropzone.contains(ev.relatedTarget)) {
      photoDropzone.classList.remove('drag-over');
    }
  });
  photoDropzone.addEventListener('drop', (ev) => {
    ev.preventDefault();
    photoDropzone.classList.remove('drag-over');
    const f = ev.dataTransfer?.files?.[0];
    if (f) loadPhotoFile(f);
  });

  // Paste screenshot from clipboard (Cmd/Ctrl+V) when Photo Translate is open
  document.addEventListener('paste', (ev) => {
    if (activeWorkspace !== 'photo') return;
    const items = ev.clipboardData?.items;
    if (!items) return;
    for (const item of items) {
      if (item.type && item.type.startsWith('image/')) {
        const file = item.getAsFile();
        if (file) {
          ev.preventDefault();
          loadPhotoFile(file);
          return;
        }
      }
    }
  });

  function renderPhotoOverlays(segs) {
    photoOverlayLayer.replaceChildren();
    const withBox = segs
      .map((seg, idx) => ({ seg, idx }))
      .filter(({ seg }) => Array.isArray(seg.bbox) && seg.bbox.length === 4);
    if (withBox.length === 0) {
      photoOverlayLayer.classList.add('hidden');
      photoOverlayToggle.classList.add('hidden');
      return;
    }
    photoOverlayToggle.classList.remove('hidden');
    for (const { seg, idx } of withBox) {
      const [x, y, w, h] = seg.bbox;
      const box = document.createElement('div');
      box.className = 'photo-bbox';
      box.style.left = `${(x * 100).toFixed(2)}%`;
      box.style.top = `${(y * 100).toFixed(2)}%`;
      box.style.width = `${Math.max(2, w * 100).toFixed(2)}%`;
      box.style.height = `${Math.max(2, h * 100).toFixed(2)}%`;
      box.title = seg.translation ? `${seg.source}\n${seg.translation}` : seg.source;
      if (seg.translation) {
        const tip = document.createElement('span');
        tip.className = 'photo-bbox-label';
        tip.textContent = seg.translation;
        box.append(tip);
      }
      box.addEventListener('click', () => {
        const target = photoOutput.querySelector(`[data-seg-idx="${idx}"]`);
        if (target) {
          target.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
          target.classList.add('seg-flash');
          setTimeout(() => target.classList.remove('seg-flash'), 900);
        }
      });
      photoOverlayLayer.append(box);
    }
    photoOverlayLayer.classList.toggle('hidden', !showPhotoOverlay);
  }

  function renderPhotoResult() {
    photoOutput.replaceChildren();
    photoFoot.classList.add('hidden');
    photoOverlayLayer.replaceChildren();
    photoOverlayLayer.classList.add('hidden');
    photoOverlayToggle.classList.add('hidden');
    if (!photoRes) return;

    if (photoRes.status !== 'ok') {
      const box = document.createElement('div');
      box.className = 'ws-error-box';
      const msg = document.createElement('div');
      msg.textContent = photoRes.message || `Vision error: ${photoRes.status}`;
      box.append(msg);
      const actions = document.createElement('div');
      actions.className = 'ws-inline-actions';
      if (photoRes.status === 'not_configured') {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'btn-sm btn-primary';
        btn.textContent = 'Open AI Providers Settings';
        btn.addEventListener('click', () => openSettings('ai'));
        actions.append(btn);
      }
      const retryBtn = document.createElement('button');
      retryBtn.type = 'button';
      retryBtn.className = photoRes.status === 'not_configured' ? 'btn-sm' : 'btn-sm btn-primary';
      retryBtn.textContent = 'Retry';
      retryBtn.addEventListener('click', () => runPhotoTranslate());
      actions.append(retryBtn);
      box.append(actions);
      photoOutput.append(box);
      return;
    }

    if (photoRes.message) {
      const warn = document.createElement('div');
      warn.className = 'ws-error-box';
      const msg = document.createElement('div');
      const iosZhRu = platformOs === 'ios' && photoRes.detected_lang === 'zh' && photoLangSel.value === 'ru';
      msg.textContent = `OCR succeeded, translation notice: ${photoRes.message}${iosZhRu ? ' iOS has no Chinese → Russian on-device translation pack. Use a configured online provider or LAN translator.' : ''}`;
      const actions = document.createElement('div');
      actions.className = 'ws-inline-actions';
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'btn-sm';
      btn.textContent = 'Open Online Translation Settings';
      btn.addEventListener('click', () => openSettings('translation'));
      const retryBtn = document.createElement('button');
      retryBtn.type = 'button';
      retryBtn.className = 'btn-sm';
      retryBtn.textContent = 'Retry translation';
      retryBtn.addEventListener('click', () => runPhotoTranslate());
      actions.append(btn, retryBtn);
      warn.append(msg, actions);
      photoOutput.append(warn);
    }

    const segs = photoRes.segments || [];
    renderPhotoOverlays(segs);
    segs.forEach((seg, idx) => {
      const card = document.createElement('div');
      card.dataset.segIdx = String(idx);
      card.className = `bi-item photo-seg-${seg.kind || 'paragraph'}${seg.line_break && idx > 0 ? ' line-start' : ''}`;

      if (seg.kind === 'code') {
        const pre = document.createElement('pre');
        pre.className = 'doc-code-pre';
        const code = document.createElement('code');
        code.textContent = seg.source;
        pre.append(code);
        card.append(pre);
        photoOutput.append(card);
        return;
      }

      if (photoDisplayMode !== 'translation' || !seg.translation) {
        const srcLine = document.createElement('div');
        srcLine.className = 'bi-src';
        if (seg.prefix) {
          const pre = document.createElement('span');
          pre.className = 'bi-prefix';
          pre.textContent = seg.prefix;
          srcLine.append(pre);
        }
        appendClickableText(srcLine, seg.source);
        card.append(srcLine);
      }

      if (photoDisplayMode !== 'source' && seg.translation) {
        const zhLine = document.createElement('div');
        zhLine.className = 'bi-zh';
        if (photoDisplayMode === 'translation' && seg.prefix) {
          const pre = document.createElement('span');
          pre.className = 'bi-prefix';
          pre.textContent = seg.prefix;
          zhLine.append(pre);
        }
        zhLine.append(document.createTextNode(seg.translation));
        card.append(zhLine);
      }

      photoOutput.append(card);
    });

    photoFoot.classList.add('hidden');
  }

  async function runPhotoTranslate() {
    if (!photoDataUrl) return;
    const reqId = ++photoReqId;
    const native = isUsingNativePhotoOcr();
    if (!native) photoRes = null;
    photoCopySrcBtn.disabled = !photoOcrRes?.source_text;
    photoCopyBiBtn.disabled = !photoOcrRes?.source_text;
    photoOverlayLayer.replaceChildren();
    photoOverlayLayer.classList.add('hidden');
    photoOverlayToggle.classList.add('hidden');
    photoRunBtn.classList.add('hidden');
    photoStopBtn.classList.remove('hidden');
    photoStatus.textContent = native && photoOcrRes ? 'Translating recognized text…' : 'Recognizing text…';
    syncPhotoOutputVisibility();
    if (!photoOcrRes) photoOutput.replaceChildren();
    photoFoot.classList.add('hidden');
    const started = Date.now();
    const timer = setInterval(() => {
      if (reqId !== photoReqId) return clearInterval(timer);
      const stage = native && photoOcrRes
        ? (platformOs === 'ios' && photoLangSel.value === 'ru' && photoOcrRes.detected_lang === 'zh'
          ? 'Translating online (iOS has no Chinese → Russian offline pack)'
          : 'Translating recognized text')
        : 'Recognizing text';
      photoStatus.textContent = `${stage}… ${Math.floor((Date.now() - started) / 1000)}s`;
    }, 1000);
    const limited = (promise, ms, stage) => new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error(`${stage} timed out after ${ms / 1000}s.`)), ms);
      promise.then(
        (value) => { clearTimeout(timeout); resolve(value); },
        (error) => { clearTimeout(timeout); reject(error); },
      );
    });
    try {
      let res;
      if (native) {
        if (!photoOcrRes) {
          const ocr = await limited(invoke('recognize_photo', { imageDataUrl: photoDataUrl }), 20000, 'OCR');
          if (reqId !== photoReqId) return;
          if (ocr.status !== 'ok') { res = ocr; }
          else {
            photoOcrRes = ocr;
            photoRes = ocr;
            photoCopySrcBtn.disabled = false;
            photoCopyBiBtn.disabled = false;
            renderPhotoResult();
            photoStatus.textContent = 'OCR complete. Translating recognized text…';
          }
        }
        if (!res) {
          const target = photoLangSel.value || 'auto';
          if (!pendingPhotoTranslation || pendingPhotoTranslation.target !== target) {
            const request = invoke('translate_ocr_photo', {
              segments: photoOcrRes.segments,
              targetLang: target,
            });
            pendingPhotoTranslation = { target, request };
            request.finally(() => { if (pendingPhotoTranslation?.request === request) pendingPhotoTranslation = null; }).catch(() => {});
          }
          res = await limited(pendingPhotoTranslation.request, 35000, 'Translation');
        }
      } else {
        res = await limited(invoke('translate_photo', {
          imageDataUrl: photoDataUrl,
          targetLang: photoLangSel.value || 'auto',
          profileId: photoProfileSel.value || null,
          engine: photoEngineSel.value || 'vlm',
        }), 60000, 'Photo analysis');
      }
      if (reqId !== photoReqId) return;
      photoRes = res;
      if (res.status === 'ok') {
        photoStatus.textContent = `${res.segments.length} segments · ${Math.floor((Date.now() - started) / 1000)}s`;
        photoCopySrcBtn.disabled = false;
        photoCopyBiBtn.disabled = false;
      } else {
        photoStatus.textContent = '';
      }
      renderPhotoResult();
    } catch (e) {
      if (reqId !== photoReqId) return;
      pendingPhotoTranslation = null;
      const errText = String(e);
      photoRes = photoOcrRes ? { ...photoOcrRes, message: errText } : {
        status: /No AI profile/i.test(errText) ? 'not_configured' : 'error',
        message: `Photo processing error: ${errText}`,
      };
      photoStatus.textContent = photoOcrRes ? 'OCR complete; translation unavailable.' : '';
      renderPhotoResult();
    } finally {
      clearInterval(timer);
      if (reqId === photoReqId) photoStopBtn.classList.add('hidden');
    }
  }

  photoRunBtn.addEventListener('click', runPhotoTranslate);
  photoStopBtn.addEventListener('click', () => {
    photoReqId += 1;
    pendingPhotoTranslation = null;
    photoStopBtn.classList.add('hidden');
    photoRes = photoOcrRes;
    if (photoOcrRes) renderPhotoResult();
    photoStatus.textContent = photoOcrRes
      ? 'Stopped waiting. Recognized text is available; you can retry translation.'
      : 'Stopped waiting. Image is ready to retry.';
    photoRunBtn.textContent = photoOcrRes ? 'Retry translation' : 'Recognize & Translate';
    photoRunBtn.classList.remove('hidden');
  });

  function flashCopyBtn(btn) {
    btn.classList.add('copied');
    setTimeout(() => { btn.classList.remove('copied'); }, 1200);
  }

  photoCopySrcBtn.addEventListener('click', () => {
    if (!photoRes?.source_text) return;
    copyText(photoRes.source_text).then((ok) => {
      if (ok) flashCopyBtn(photoCopySrcBtn);
    }).catch(() => {});
  });

  photoCopyBiBtn.addEventListener('click', () => {
    if (!photoRes?.segments?.length) return;
    const text = photoRes.segments
      .map((s) => (s.translation ? `${s.prefix}${s.source}\n${s.translation}` : `${s.prefix}${s.source}`))
      .join('\n\n');
    copyText(text).then((ok) => {
      if (ok) flashCopyBtn(photoCopyBiBtn);
    }).catch(() => {});
  });

  // =========================================================================
  // 2. DOCUMENT IMPORT TRANSLATE (.md / .txt / .html)
  // =========================================================================
  let currentDoc = null; // LoadedDocument
  let docTranslations = {}; // block_hash -> DocBlockTranslation
  let docDisplayMode = localStorage.getItem('hy_doc_mode') || 'bilingual';
  let docTranslating = false;
  let docCancelFlag = false;
  let docLastSource = null; // { kind: 'path', path } | { kind: 'content', title, content, format }
  const savedDocLang = localStorage.getItem('hy_doc_target_lang');
  if (docLangSel && savedDocLang && ['auto', 'zh', 'en', 'ru'].includes(savedDocLang)) {
    docLangSel.value = savedDocLang;
  }
  function currentDocTargetLang() {
    const v = docLangSel?.value || 'auto';
    return v === 'auto' ? null : v;
  }
  docLangSel?.addEventListener('change', () => {
    localStorage.setItem('hy_doc_target_lang', docLangSel.value || 'auto');
    onTranslationSettingsChanged();
  });

  function syncDocModeButtons() {
    docModeToggle.querySelectorAll('.tr-seg-btn').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.docMode === docDisplayMode);
    });
  }

  docModeToggle.addEventListener('click', (ev) => {
    const btn = ev.target.closest('.tr-seg-btn');
    if (!btn) return;
    docDisplayMode = btn.dataset.docMode || 'bilingual';
    localStorage.setItem('hy_doc_mode', docDisplayMode);
    syncDocModeButtons();
    if (window.__hyPdfReader?.isActive?.()) {
      window.__hyPdfReader.setDisplayMode(docDisplayMode);
    } else {
      renderDocument();
    }
  });
  syncDocModeButtons();

  docOpenTrSettingsBtn.addEventListener('click', () => openSettings('translation'));

  function showDocError(msg) {
    if (!msg) {
      docErrorBar.classList.add('hidden');
      docErrorText.textContent = '';
      return;
    }
    docErrorText.textContent = msg;
    docErrorBar.classList.remove('hidden');
  }

  function updateDocProgress() {
    if (!currentDoc) return;
    const total = currentDoc.translatable_count || 0;
    let done = 0;
    let cachedCount = 0;
    for (const b of currentDoc.blocks) {
      if (!b.translatable) continue;
      const tr = docTranslations[b.hash];
      if (tr) {
        done += 1;
        if (tr.cached) cachedCount += 1;
      }
    }
    const pct = total > 0 ? Math.round((done / total) * 100) : 100;
    const warn = currentDoc.warning ? ` · ${currentDoc.warning}` : '';
    docProgressText.textContent = `${done} / ${total} blocks translated${cachedCount > 0 ? ` (${cachedCount} cached)` : ''}${warn}`;
    docProgressFill.style.width = `${pct}%`;
    docProgressWrap.classList.toggle('hidden', total === 0);
    docTranslateAllBtn.disabled = docTranslating || total === 0;
    docTranslateAllBtn.textContent = done >= total && total > 0 ? 'All Translated ✓' : 'Translate All';
  }

  function renderBlockInner(el, block) {
    el.replaceChildren();
    const tr = docTranslations[block.hash];

    // Non-translatable structural blocks
    if (block.kind === 'hr') {
      el.append(document.createElement('hr'));
      return;
    }
    if (block.kind === 'code_block') {
      if (block.lang) {
        const tag = document.createElement('div');
        tag.className = 'doc-code-lang';
        tag.textContent = block.lang;
        el.append(tag);
      }
      const pre = document.createElement('pre');
      pre.className = 'doc-code-pre';
      const code = document.createElement('code');
      code.textContent = block.text;
      pre.append(code);
      el.append(pre);
      return;
    }

    // Per-block manual action button
    if (block.translatable) {
      const actBtn = document.createElement('button');
      actBtn.type = 'button';
      actBtn.className = 'doc-block-btn';
      actBtn.textContent = tr ? '↻' : 'Translate';
      actBtn.title = tr ? 'Re-translate this block' : 'Translate this block';
      actBtn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        translateSingleBlock(block, Boolean(tr));
      });
      el.append(actBtn);
    }

    if (block.kind === 'table') {
      const table = document.createElement('table');
      table.className = 'doc-table';
      block.rows.forEach((row, rIdx) => {
        const trEl = document.createElement('tr');
        const trRow = tr?.table_rows?.[rIdx];
        row.forEach((cell, cIdx) => {
          const td = document.createElement(rIdx === 0 ? 'th' : 'td');
          const trCell = trRow?.[cIdx];
          if (docDisplayMode !== 'translation' || !trCell) {
            const srcDiv = document.createElement('div');
            srcDiv.className = 'doc-src-line';
            appendClickableText(srcDiv, cell);
            td.append(srcDiv);
          }
          if (docDisplayMode !== 'original' && trCell && trCell.trim() && trCell.trim() !== cell.trim()) {
            const zhDiv = document.createElement('div');
            zhDiv.className = 'doc-zh-line';
            zhDiv.textContent = trCell;
            td.append(zhDiv);
          }
          trEl.append(td);
        });
        table.append(trEl);
      });
      el.append(table);
      return;
    }

    const wrap = document.createElement('div');
    wrap.className = `doc-block-content doc-kind-${block.kind}${block.kind === 'heading' ? ` doc-h${Math.min(6, Math.max(1, block.level || 1))}` : ''}`;
    if (block.kind === 'list_item' && block.level > 0) {
      wrap.style.marginLeft = `${block.level * 18}px`;
    }

    if (tr && Array.isArray(tr.segments) && tr.segments.length > 0) {
      tr.segments.forEach((seg, idx) => {
        const sent = document.createElement('div');
        sent.className = 'doc-sent';
        if (docDisplayMode !== 'translation') {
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
        if (docDisplayMode !== 'original' && seg.translation) {
          const zhDiv = document.createElement('div');
          zhDiv.className = 'doc-zh-line';
          if (docDisplayMode === 'translation' && idx === 0 && block.prefix && block.kind === 'list_item') {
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

  function syncDocActiveControls() {
    const hasDoc = Boolean(currentDoc || window.__hyPdfReader?.isActive?.());
    docActiveControls?.classList.toggle('hidden', !hasDoc);
  }

  function renderDocument() {
    docReader.replaceChildren();
    if (!currentDoc) {
      docDropzone.classList.remove('hidden');
      docReader.classList.add('hidden');
      docMetaBar.classList.add('hidden');
      docProgressWrap.classList.add('hidden');
      docTranslateAllBtn.disabled = true;
      syncDocActiveControls();
      return;
    }
    docDropzone.classList.add('hidden');
    docReader.classList.remove('hidden');
    docMetaBar.classList.remove('hidden');
    docTitleEl.textContent = currentDoc.title;
    docFormatPill.textContent = String(currentDoc.format || '').toUpperCase();
    syncDocActiveControls();

    for (const block of currentDoc.blocks) {
      const el = document.createElement('div');
      el.className = `doc-block doc-wrap-${block.kind}`;
      el.dataset.blockId = String(block.id);
      renderBlockInner(el, block);
      docReader.append(el);
    }
    updateDocProgress();
  }

  function applyLoadedDocument(loaded, sourceMeta) {
    window.__hyPdfReader?.close?.();
    docTranslateAllBtn.classList.remove('hidden');
    docCancelFlag = true;
    docTranslating = false;
    docStopBtn.classList.add('hidden');
    currentDoc = loaded;
    docLastSource = sourceMeta;
    docTranslations = Object.assign({}, loaded.cached_translations || {});
    showDocError('');
    renderDocument();
  }

  async function openDocumentFromFileObject(file) {
    if (!file) return;
    if (/\.pdf$/i.test(file.name || '') || file.type === 'application/pdf') {
      currentDoc = null;
      docReader.classList.add('hidden');
      docDropzone.classList.add('hidden');
      docTranslateAllBtn.classList.add('hidden');
      docStopBtn.classList.add('hidden');
      await window.__hyPdfReader?.openFromFile?.(file);
      if (!window.__hyPdfReader?.isActive?.() && !currentDoc) {
        docDropzone.classList.remove('hidden');
        docTranslateAllBtn.classList.remove('hidden');
      }
      syncDocActiveControls();
      return;
    }
    try {
      showDocError('');
      const content = await file.text();
      const loaded = await invoke('parse_text_document', {
        title: file.name || 'Untitled.md',
        content,
        format: '',
        targetLang: currentDocTargetLang(),
      });
      applyLoadedDocument(loaded, {
        kind: 'content',
        title: file.name || 'Untitled.md',
        content,
        format: loaded.format,
      });
    } catch (e) {
      showDocError(String(e));
    }
  }

  async function openDocumentFromPath(picked) {
    if (!picked) return;
    try {
      showDocError('');
      if (/\.pdf$/i.test(picked)) {
        currentDoc = null;
        docReader.classList.add('hidden');
        docDropzone.classList.add('hidden');
        docTranslateAllBtn.classList.add('hidden');
        docStopBtn.classList.add('hidden');
        await window.__hyPdfReader?.openFromPath?.(picked);
        if (!window.__hyPdfReader?.isActive?.() && !currentDoc) {
          docDropzone.classList.remove('hidden');
          docTranslateAllBtn.classList.remove('hidden');
        }
        syncDocActiveControls();
        return;
      }
      const loaded = await invoke('load_text_document', {
        path: picked,
        targetLang: currentDocTargetLang(),
      });
      applyLoadedDocument(loaded, { kind: 'path', path: picked });
    } catch (e) {
      showDocError(String(e));
    }
  }

  async function triggerImportDocument() {
    // On iOS/Android, Tauri dialog.open returns sandboxed content:// / security-scoped URIs
    // that std::fs::read cannot open directly. Use native WebView <input type="file"> instead.
    if (isMobilePlatform || document.body.classList.contains('is-mobile')) {
      docFileInput.click();
      return;
    }
    if (window.__TAURI__?.dialog?.open) {
      let picked = null;
      try {
        const path = await window.__TAURI__.dialog.open({
          multiple: false,
          filters: [{ name: 'Documents (PDF, Markdown, TXT, HTML)', extensions: ['pdf', 'md', 'markdown', 'txt', 'html', 'htm'] }],
        });
        if (!path) return;
        picked = Array.isArray(path) ? path[0] : path;
      } catch (_) {
        // Fall back to standard file input when dialog plugin is unavailable
        docFileInput.click();
        return;
      }
      if (picked) {
        await openDocumentFromPath(picked);
      }
      return;
    }
    docFileInput.click();
  }

  docImportBtn.addEventListener('click', triggerImportDocument);
  docEmptyImportBtn.addEventListener('click', triggerImportDocument);
  docFileInput.addEventListener('change', () => {
    const f = docFileInput.files?.[0];
    if (f) openDocumentFromFileObject(f);
    docFileInput.value = '';
  });

  // Drag & Drop document onto doc view (HTML5 fallback for browser/dev mode)
  ['dragenter', 'dragover'].forEach((evt) => {
    docView.addEventListener(evt, (ev) => {
      ev.preventDefault();
      docDropzone.classList.add('drag-over');
      docView.classList.add('drag-over');
    });
  });
  docView.addEventListener('dragleave', (ev) => {
    ev.preventDefault();
    if (!ev.relatedTarget || !docView.contains(ev.relatedTarget)) {
      docDropzone.classList.remove('drag-over');
      docView.classList.remove('drag-over');
    }
  });
  docView.addEventListener('drop', (ev) => {
    ev.preventDefault();
    docDropzone.classList.remove('drag-over');
    docView.classList.remove('drag-over');
    const f = ev.dataTransfer?.files?.[0];
    if (f) openDocumentFromFileObject(f);
  });

  // Tauri 2 native desktop drag-and-drop (macOS WKWebView / Windows WebView2 / Linux WebKitGTK).
  // With default dragDropEnabled=true, Wry intercepts OS file drops before HTML5 DOM drop fires,
  // emitting tauri://drag-{enter,over,drop,leave} with real local filesystem paths.
  function isSettingsModalOpen() {
    return Boolean(settingsModal && !settingsModal.classList.contains('hidden'));
  }

  function handleNativeDragDrop(payload) {
    if (!payload || !payload.type) return;
    if (payload.type === 'leave' || payload.type === 'cancel') {
      clearDragHighlights();
      return;
    }
    if (isSettingsModalOpen() || (activeWorkspace !== 'doc' && activeWorkspace !== 'photo')) {
      clearDragHighlights();
      return;
    }
    if (payload.type === 'enter' || payload.type === 'over') {
      if (activeWorkspace === 'doc') {
        docDropzone.classList.add('drag-over');
        docView.classList.add('drag-over');
      } else if (activeWorkspace === 'photo') {
        photoDropzone.classList.add('drag-over');
      }
      return;
    }
    if (payload.type === 'drop') {
      clearDragHighlights();
      const picked = Array.isArray(payload.paths) ? payload.paths[0] : null;
      if (!picked) return;
      if (activeWorkspace === 'doc') {
        openDocumentFromPath(picked);
      } else if (activeWorkspace === 'photo') {
        loadPhotoFromPath(picked);
      }
    }
  }

  function initNativeDragDrop() {
    const currentWin = window.__TAURI__?.webviewWindow?.getCurrentWebviewWindow?.()
      || window.__TAURI__?.webview?.getCurrentWebview?.();
    if (currentWin && typeof currentWin.onDragDropEvent === 'function') {
      Promise.resolve(currentWin.onDragDropEvent((ev) => {
        handleNativeDragDrop(ev?.payload);
      })).catch(() => {});
      return;
    }
    if (window.__TAURI__?.event?.listen) {
      Promise.resolve(window.__TAURI__.event.listen('tauri://drag-enter', ({ payload }) => {
        handleNativeDragDrop({ type: 'enter', paths: payload?.paths || [] });
      })).catch(() => {});
      Promise.resolve(window.__TAURI__.event.listen('tauri://drag-over', () => {
        handleNativeDragDrop({ type: 'over' });
      })).catch(() => {});
      Promise.resolve(window.__TAURI__.event.listen('tauri://drag-leave', () => {
        handleNativeDragDrop({ type: 'leave' });
      })).catch(() => {});
      Promise.resolve(window.__TAURI__.event.listen('tauri://drag-drop', ({ payload }) => {
        handleNativeDragDrop({ type: 'drop', paths: payload?.paths || [] });
      })).catch(() => {});
    }
  }
  initNativeDragDrop();

  async function translateSingleBlock(block, bypassCache = false) {
    if (!currentDoc || !block.translatable) return { ok: true };
    const blockEl = docReader.querySelector(`[data-block-id="${block.id}"]`);
    if (blockEl) blockEl.classList.add('translating');
    try {
      const res = await invoke('translate_document_block', {
        docHash: currentDoc.doc_hash,
        block,
        bypassCache,
        targetLang: currentDocTargetLang(),
      });
      if (res.status === 'ok' && res.result) {
        docTranslations[block.hash] = res.result;
        if (blockEl) renderBlockInner(blockEl, block);
        updateDocProgress();
        showDocError('');
        return { ok: true };
      }
      if (res.status === 'skipped') return { ok: true };
      const msg = res.message || `Translation failed: ${res.status}`;
      showDocError(msg);
      const fatal = ['provider_disabled', 'not_configured', 'offline_unavailable'].includes(res.status);
      return { ok: false, fatal, message: msg };
    } catch (e) {
      const msg = String(e);
      showDocError(msg);
      return { ok: false, fatal: false, message: msg };
    } finally {
      if (blockEl) blockEl.classList.remove('translating');
    }
  }

  docTranslateAllBtn.addEventListener('click', async () => {
    if (!currentDoc || docTranslating) return;
    const pending = currentDoc.blocks.filter((b) => b.translatable && !docTranslations[b.hash]);
    if (pending.length === 0) return;

    docTranslating = true;
    docCancelFlag = false;
    showDocError('');
    docTranslateAllBtn.disabled = true;
    docStopBtn.classList.remove('hidden');

    const CONCURRENCY = 2;
    let cursor = 0;

    async function worker() {
      while (!docCancelFlag) {
        const myIdx = cursor++;
        if (myIdx >= pending.length) break;
        const outcome = await translateSingleBlock(pending[myIdx], false);
        if (!outcome.ok && outcome.fatal) {
          docCancelFlag = true;
          break;
        }
      }
    }

    await Promise.all(Array.from({ length: Math.min(CONCURRENCY, pending.length) }, () => worker()));

    docTranslating = false;
    docStopBtn.classList.add('hidden');
    updateDocProgress();
  });

  docStopBtn.addEventListener('click', () => {
    docCancelFlag = true;
    docStopBtn.classList.add('hidden');
  });

  docClearCacheBtn.addEventListener('click', async () => {
    if (window.__hyPdfReader?.isActive?.()) {
      await window.__hyPdfReader.clearCache();
      return;
    }
    if (!currentDoc) return;
    try {
      await invoke('clear_document_cache', { docHash: currentDoc.doc_hash });
      docTranslations = {};
      renderDocument();
      showDocError('');
    } catch (e) {
      showDocError(`Clear cache failed: ${e}`);
    }
  });

  async function exportBilingualPayload(title, format, blocks, translations) {
    const ext = format === 'html' ? 'html' : 'md';
    const baseName = String(title || 'document').replace(/\.[^.]+$/, '') || 'document';
    const defaultName = `${baseName}.bilingual.${ext}`;

    const mobile = isMobilePlatform || document.body.classList.contains('is-mobile');
    if (!mobile) {
      try {
        if (window.__TAURI__?.dialog?.save) {
          const savePath = await window.__TAURI__.dialog.save({
            defaultPath: defaultName,
            filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
          });
          if (!savePath) return;
          await invoke('export_document_bilingual', {
            title,
            format: ext,
            blocks,
            translations,
            savePath,
          });
          docProgressText.textContent = `Exported ${defaultName} ✓`;
          setTimeout(() => {
            if (window.__hyPdfReader?.isActive?.()) window.__hyPdfReader.updateProgress();
            else updateDocProgress();
          }, 2000);
          return;
        }
      } catch (_) {
        // Fallback below
      }
    }

    try {
      const content = await invoke('export_document_bilingual', {
        title,
        format: ext,
        blocks,
        translations,
        savePath: null,
      });
      const mime = ext === 'html' ? 'text/html;charset=utf-8' : 'text/markdown;charset=utf-8';
      // On Android, use native FileProvider Share Sheet (Android WebView lacks navigator.share({ files }))
      if (mobile) {
        try {
          const handledNative = await invoke('share_export_file', {
            filename: defaultName,
            content,
            mime,
          });
          if (handledNative) {
            docProgressText.textContent = `Shared ${defaultName} ✓`;
            setTimeout(() => {
              if (window.__hyPdfReader?.isActive?.()) window.__hyPdfReader.updateProgress();
              else updateDocProgress();
            }, 2200);
            return;
          }
        } catch (_) {
          // Fall through to Web Share / clipboard fallback
        }
      }
      // On iOS, prefer native Web Share Sheet (Save to Files / AirDrop / Apps)
      if (mobile && typeof navigator.share === 'function' && typeof File === 'function') {
        try {
          const file = new File([content], defaultName, { type: mime });
          if (!navigator.canShare || navigator.canShare({ files: [file] })) {
            await navigator.share({ files: [file], title: defaultName });
            return;
          }
        } catch (shareErr) {
          if (shareErr?.name === 'AbortError') return;
        }
      }
      if (mobile) {
        const ok = await copyText(content);
        docProgressText.textContent = ok ? `Copied ${ext.toUpperCase()} to clipboard ✓` : 'Export unavailable on this device.';
        setTimeout(() => {
          if (window.__hyPdfReader?.isActive?.()) window.__hyPdfReader.updateProgress();
          else updateDocProgress();
        }, 2200);
        return;
      }
      const blob = new Blob([content], { type: mime });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = defaultName;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (e) {
      showDocError(`Export failed: ${e}`);
    }
  }

  async function exportCurrentDocument(format) {
    if (window.__hyPdfReader?.isActive?.()) {
      const payload = window.__hyPdfReader.getExportPayload();
      if (payload) {
        await exportBilingualPayload(payload.title, format, payload.blocks, payload.translations);
      }
      return;
    }
    if (!currentDoc) return;
    await exportBilingualPayload(currentDoc.title, format, currentDoc.blocks, docTranslations);
  }

  docExportMdBtn.addEventListener('click', () => exportCurrentDocument('md'));
  docExportHtmlBtn.addEventListener('click', () => exportCurrentDocument('html'));

  async function onTranslationSettingsChanged() {
    if (activeWorkspace === 'photo' && photoDataUrl) {
      runPhotoTranslate();
    }
    if (window.__hyPdfReader?.isActive?.()) {
      await window.__hyPdfReader.onTranslationSettingsChanged();
      return;
    }
    if (!currentDoc || !docLastSource || docTranslating) return;
    try {
      let reloaded = null;
      if (docLastSource.kind === 'path') {
        reloaded = await invoke('load_text_document', {
          path: docLastSource.path,
          targetLang: currentDocTargetLang(),
        });
      } else {
        reloaded = await invoke('parse_text_document', {
          title: docLastSource.title,
          content: docLastSource.content,
          format: docLastSource.format,
          targetLang: currentDocTargetLang(),
        });
      }
      if (reloaded) {
        applyLoadedDocument(reloaded, docLastSource);
      }
    } catch (_) {}
  }

  // Expose hooks to app.js and pdf_reader.js
  window.__hyPhotoDoc = {
    showDictionary: () => setWorkspace('dict', true),
    getActiveWorkspace: () => activeWorkspace,
    syncAiProfiles,
    syncPlatformInfo,
    onTranslationSettingsChanged,
    openPhotoFromDataUrl: loadPhotoDataUrlDirectly,
    showDocError,
    getDocDisplayMode: () => docDisplayMode,
    getDocTargetLang: () => currentDocTargetLang(),
    isDocWorkspaceActive: () => activeWorkspace === 'doc',
  };

  syncAiProfiles(ui.getAiConfig());
  const info = ui.getPlatformInfo?.();
  if (info && info.os) syncPlatformInfo(info);
})();
