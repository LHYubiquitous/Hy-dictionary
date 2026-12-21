// Android Offline Real-Time Voice Translation Workspace (RU <-> ZH) & Settings Voice Model Manager
// Minimalist exception-only UI: green Ready indicator when healthy, live meter only while recording,
// clean translation-first cards with compact SVG copy icon. Zero innerHTML anywhere.

(function initOfflineVoiceWorkspace() {
  const ui = window.__hyUi;
  if (!ui) return;

  const {
    invoke,
    copyText,
    appendClickableText,
    hidePopover,
    openSettings,
    queueInstall,
    cancelInstall,
    installJob,
  } = ui;

  // Navigation & workspace containers
  const dictView = document.getElementById('dict-view');
  const photoView = document.getElementById('photo-view');
  const docView = document.getElementById('doc-view');
  const voiceView = document.getElementById('voice-view');
  const voiceOpenBtn = document.getElementById('voice-open');
  const voiceBackBtn = document.getElementById('voice-back');

  // Voice workspace DOM
  const voiceReadyIndicator = document.getElementById('voice-ready-indicator');
  const voicePacksBtn = document.getElementById('voice-packs-btn');
  const voiceDirToggle = document.getElementById('voice-direction-toggle');
  const voiceReadinessBar = document.getElementById('voice-readiness-bar');
  const voiceReadinessText = document.getElementById('voice-readiness-text');
  const voiceOpenSettingsBtn = document.getElementById('voice-open-settings');
  const voicePermBar = document.getElementById('voice-perm-bar');
  const voicePermText = document.getElementById('voice-perm-text');
  const voiceGrantPermBtn = document.getElementById('voice-grant-perm');
  const voiceOpenAppSettingsBtn = document.getElementById('voice-open-app-settings');
  const voiceDiagBar = document.getElementById('voice-diag-bar');
  const voiceDiagText = document.getElementById('voice-diag-text');
  const voiceDiagDismissBtn = document.getElementById('voice-diag-dismiss');
  const voiceMicBtn = document.getElementById('voice-mic-btn');
  const voiceClearBtn = document.getElementById('voice-clear-btn');
  const voiceLiveStrip = document.getElementById('voice-live-strip');
  const voiceRecDot = document.getElementById('voice-rec-dot');
  const voiceVadPill = document.getElementById('voice-vad-pill');
  const voiceTimerEl = document.getElementById('voice-timer');
  const voiceLevelLabel = document.getElementById('voice-level-label');
  const voiceMeterBarsWrap = document.getElementById('voice-meter-bars');
  const voiceLevelBar = document.getElementById('voice-level-bar');
  const voicePartialCard = document.getElementById('voice-partial-card');
  const voicePartialText = document.getElementById('voice-partial-text');
  const voiceEmpty = document.getElementById('voice-empty');
  const voiceEmptyTitle = document.getElementById('voice-empty-title');
  const voiceFeed = document.getElementById('voice-feed');

  // Settings -> Translation -> Offline Voice Models DOM
  const voiceModelsGroup = document.getElementById('voice-models-group');
  const voiceModelsSummary = document.getElementById('voice-models-summary');
  const voiceModelsList = document.getElementById('voice-models-list');
  const voiceModelImportBtn = document.getElementById('voice-model-import');
  const voiceModelImportCancelBtn = document.getElementById('voice-model-import-cancel');
  const voiceModelImportMsg = document.getElementById('voice-model-import-msg');

  const SVG_NS = 'http://www.w3.org/2000/svg';
  const METER_BAR_COUNT = 12;

  let supportsOfflineVoice = false;
  let isMobilePlatform = false;
  let isWorkspaceActive = false;
  let direction = localStorage.getItem('hy_voice_direction') === 'zh-ru' ? 'zh-ru' : 'ru-zh';
  let listening = false;
  let starting = false;
  let permDeniedOnce = false;
  let voiceStatus = null;
  let utterances = [];
  let currentStage = 'idle'; // 'idle' | 'listening' | 'speech' | 'recognizing' | 'translating'
  let liveEventsReceived = 0;
  let lastLiveLevel = 0;
  let timerStartedAt = 0;
  let timerHandle = null;

  const meterBars = [];
  const meterHistory = new Array(METER_BAR_COUNT).fill(0);
  const voiceModelProgress = new Map();
  const voiceModelErrors = new Map();
  const renderedUtteranceIds = new Set();

  if (voiceMeterBarsWrap) {
    voiceMeterBarsWrap.replaceChildren();
    for (let i = 0; i < METER_BAR_COUNT; i++) {
      const bar = document.createElement('div');
      bar.className = 'voice-meter-bar';
      voiceMeterBarsWrap.append(bar);
      meterBars.push(bar);
    }
  }

  function createCopyIconSvg(checked) {
    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '2');
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    svg.setAttribute('aria-hidden', 'true');
    if (checked) {
      const path = document.createElementNS(SVG_NS, 'path');
      path.setAttribute('d', 'M20 6L9 17l-5-5');
      svg.append(path);
    } else {
      const rect = document.createElementNS(SVG_NS, 'rect');
      rect.setAttribute('x', '9');
      rect.setAttribute('y', '9');
      rect.setAttribute('width', '13');
      rect.setAttribute('height', '13');
      rect.setAttribute('rx', '2');
      const path = document.createElementNS(SVG_NS, 'path');
      path.setAttribute('d', 'M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1');
      svg.append(rect, path);
    }
    return svg;
  }

  function formatTimer(ms) {
    const totalSec = Math.max(0, Math.floor(ms / 1000));
    const mm = String(Math.floor(totalSec / 60)).padStart(2, '0');
    const ss = String(totalSec % 60).padStart(2, '0');
    return `${mm}:${ss}`;
  }

  function syncLiveStripVisibility() {
    if (!voiceLiveStrip) return;
    const active = listening || starting || currentStage === 'recognizing' || currentStage === 'translating';
    voiceLiveStrip.classList.toggle('hidden', !active);
  }

  function startTimer(initialElapsedMs = 0) {
    timerStartedAt = Date.now() - Math.max(0, Number(initialElapsedMs) || 0);
    if (voiceTimerEl) {
      voiceTimerEl.textContent = formatTimer(Date.now() - timerStartedAt);
      voiceTimerEl.classList.remove('hidden');
    }
    voiceRecDot?.classList.remove('hidden');
    if (timerHandle) clearInterval(timerHandle);
    timerHandle = setInterval(() => {
      if (!listening) return;
      if (voiceTimerEl) voiceTimerEl.textContent = formatTimer(Date.now() - timerStartedAt);
    }, 250);
  }

  function stopTimer() {
    if (timerHandle) {
      clearInterval(timerHandle);
      timerHandle = null;
    }
    voiceRecDot?.classList.add('hidden');
    voiceTimerEl?.classList.add('hidden');
  }

  function updateLevelMeter(level, isSpeech) {
    const clamped = Math.max(0, Math.min(1, Number(level) || 0));
    const speaking = Boolean(isSpeech);
    lastLiveLevel = clamped;
    const pct = Math.round(clamped * 100);
    voiceLiveStrip?.classList.toggle('voice-speech-active', speaking);
    if (voiceLevelBar) {
      voiceLevelBar.style.width = `${pct}%`;
      voiceLevelBar.classList.toggle('speech', speaking);
    }
    if (voiceLevelLabel) {
      voiceLevelLabel.textContent = listening ? `${pct}%` : '';
    }
    meterHistory.shift();
    meterHistory.push(clamped);
    for (let i = 0; i < meterBars.length; i++) {
      const val = meterHistory[i];
      const h = Math.max(14, Math.min(100, Math.round(14 + val * 86)));
      const bar = meterBars[i];
      bar.style.height = `${h}%`;
      bar.classList.toggle('speech', speaking && val >= 0.04);
      bar.classList.toggle('active', !speaking && val >= 0.04);
    }
  }

  function resetLevelMeter() {
    meterHistory.fill(0);
    lastLiveLevel = 0;
    voiceLiveStrip?.classList.remove('voice-speech-active');
    if (voiceLevelBar) {
      voiceLevelBar.style.width = '0%';
      voiceLevelBar.classList.remove('speech');
    }
    if (voiceLevelLabel) voiceLevelLabel.textContent = '';
    for (const bar of meterBars) {
      bar.style.height = '14%';
      bar.classList.remove('active', 'speech');
    }
  }

  function setStagePill(stage) {
    currentStage = stage;
    if (voiceVadPill) {
      voiceVadPill.classList.remove('voice-stage-busy');
      if (stage === 'recognizing') {
        voiceVadPill.textContent = '离线识别中…';
        voiceVadPill.classList.add('voice-stage-busy');
        voiceVadPill.classList.remove('hidden');
      } else if (stage === 'translating') {
        voiceVadPill.textContent = '离线翻译中…';
        voiceVadPill.classList.add('voice-stage-busy');
        voiceVadPill.classList.remove('hidden');
      } else {
        voiceVadPill.textContent = '';
        voiceVadPill.classList.add('hidden');
      }
    }
    voiceLiveStrip?.classList.toggle('voice-speech-active', stage === 'speech');
    syncLiveStripVisibility();
  }

  function showDiagnostic(message) {
    if (!voiceDiagBar || !voiceDiagText) return;
    const text = String(message || '').trim();
    if (!text) {
      voiceDiagBar.classList.add('hidden');
      return;
    }
    voiceDiagText.textContent = text;
    voiceDiagBar.classList.remove('hidden');
  }

  function clearDiagnostic() {
    if (voiceDiagBar) voiceDiagBar.classList.add('hidden');
    if (voiceDiagText) voiceDiagText.textContent = '';
  }

  function dirLabel(dir) {
    return dir === 'zh-ru' ? 'ZH → RU' : 'RU → ZH';
  }

  function formatMissingPacksBrief(readiness) {
    const names = [];
    for (const id of readiness?.missing_voice_models || []) {
      if (id === 'silero-vad') names.push('VAD');
      else if (id === 'asr-ru') names.push('俄语语音包');
      else if (id === 'asr-zh') names.push('中文语音包');
      else names.push(id);
    }
    for (const id of readiness?.missing_argos_packs || []) {
      names.push(`${String(id).toUpperCase()} 翻译包`);
    }
    return names.length ? `缺少：${names.join('、')}` : '请先安装所需离线模型包';
  }

  function syncDirectionButtons() {
    if (!voiceDirToggle) return;
    voiceDirToggle.querySelectorAll('.voice-dir-btn').forEach((btn) => {
      const active = btn.dataset.voiceDir === direction;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-selected', active ? 'true' : 'false');
    });
    renderReadinessAndControls();
  }

  function currentReadiness() {
    if (!voiceStatus) return null;
    return direction === 'zh-ru' ? voiceStatus.zh_ru : voiceStatus.ru_zh;
  }

  function renderReadinessAndControls() {
    const readiness = currentReadiness();
    const runtime = voiceStatus?.runtime || {};
    const sherpaAvailable = Boolean(runtime.sherpaAvailable);
    const permGranted = Boolean(runtime.micPermissionGranted);
    const isReady = Boolean(voiceStatus && sherpaAvailable && readiness?.ready);

    // Exception-only status: green borderless "● Ready" when healthy; alert card ONLY when missing/broken
    voiceReadyIndicator?.classList.toggle('hidden', !isReady);

    if (voiceReadinessBar && voiceReadinessText) {
      if (!voiceStatus || isReady) {
        voiceReadinessBar.classList.add('hidden');
      } else if (!sherpaAvailable) {
        voiceReadinessBar.classList.remove('hidden');
        voiceReadinessText.textContent = '当前安装包未内置离线语音引擎';
      } else {
        voiceReadinessBar.classList.remove('hidden');
        voiceReadinessText.textContent = formatMissingPacksBrief(readiness);
      }
    }

    if (voicePermBar && voicePermText && voiceGrantPermBtn && voiceOpenAppSettingsBtn) {
      if (supportsOfflineVoice && voiceStatus && !permGranted) {
        voicePermBar.classList.remove('hidden');
        voicePermText.textContent = permDeniedOnce
          ? '麦克风权限已拒绝，请在系统设置中开启'
          : '需要麦克风权限才能离线语音翻译';
        voiceOpenAppSettingsBtn.classList.toggle('hidden', !permDeniedOnce);
      } else {
        voicePermBar.classList.add('hidden');
      }
    }

    if (voiceMicBtn) {
      const canStart = supportsOfflineVoice && isReady;
      voiceMicBtn.disabled = starting || (!listening && !canStart);
      voiceMicBtn.classList.toggle('voice-mic-active', listening);
      voiceMicBtn.setAttribute('aria-pressed', listening ? 'true' : 'false');
      if (starting) {
        voiceMicBtn.textContent = listening ? '识别中…' : '准备中…';
      } else if (listening) {
        voiceMicBtn.textContent = '停止';
      } else {
        voiceMicBtn.textContent = '开始说话';
      }
    }

    voiceClearBtn?.classList.toggle('hidden', utterances.length === 0);

    if (!listening && !starting && currentStage !== 'translating' && currentStage !== 'recognizing') {
      setStagePill('idle');
      stopTimer();
      resetLevelMeter();
    } else {
      syncLiveStripVisibility();
    }
  }

  function renderUtteranceFeed() {
    if (!voiceFeed || !voiceEmpty) return;
    voiceEmpty.classList.toggle('hidden', utterances.length > 0);
    voiceClearBtn?.classList.toggle('hidden', utterances.length === 0);
    voiceFeed.replaceChildren();

    for (const item of utterances) {
      const card = document.createElement('article');
      card.className = 'voice-card';
      card.dataset.utteranceId = String(item.utteranceId);

      const head = document.createElement('div');
      head.className = 'voice-card-head';

      const dirTag = document.createElement('span');
      dirTag.className = 'voice-card-dir';
      dirTag.textContent = dirLabel(item.direction);
      head.append(dirTag);

      const copyPayload = item.translationText || item.sourceText || '';
      if (copyPayload) {
        const copyBtn = document.createElement('button');
        copyBtn.type = 'button';
        copyBtn.className = 'voice-copy-icon-btn';
        copyBtn.setAttribute('aria-label', 'Copy translation');
        copyBtn.title = '复制译文';
        copyBtn.append(createCopyIconSvg(false));
        copyBtn.addEventListener('click', async () => {
          const ok = await copyText(item.translationText || item.sourceText || '');
          if (ok) {
            copyBtn.classList.add('copied');
            copyBtn.replaceChildren(createCopyIconSvg(true));
            setTimeout(() => {
              copyBtn.classList.remove('copied');
              copyBtn.replaceChildren(createCopyIconSvg(false));
            }, 1400);
          }
        });
        head.append(copyBtn);
      }
      card.append(head);

      const srcBlock = document.createElement('div');
      srcBlock.className = 'voice-src-text';
      appendClickableText(srcBlock, item.sourceText || '');
      card.append(srcBlock);

      const trBlock = document.createElement('div');
      trBlock.className = 'voice-tr-text';
      if (item.translating) {
        trBlock.classList.add('voice-tr-pending');
        trBlock.textContent = '翻译中…';
      } else if (item.translationError) {
        trBlock.classList.add('voice-tr-error');
        trBlock.textContent = item.translationError;
      } else {
        appendClickableText(trBlock, item.translationText || '');
      }
      card.append(trBlock);

      voiceFeed.append(card);
    }
  }

  async function translateRecognizedSegment(item) {
    setStagePill('translating');
    try {
      const res = await invoke('voice_translate_utterance', {
        text: item.sourceText,
        direction: item.direction,
      });
      item.translating = false;
      item.translationText = res?.translation || '';
      item.translationError = item.translationText ? '' : (res?.message || '翻译结果为空');
    } catch (e) {
      item.translating = false;
      item.translationError = String(e);
      showDiagnostic(`离线翻译失败: ${e}`);
    }
    setStagePill(listening ? 'listening' : 'idle');
    renderUtteranceFeed();
  }

  function handleSegmentEvent(payload) {
    const text = String(payload?.text || '').trim();
    if (!text) return;
    const uid = Number(payload?.utteranceId || Date.now());
    if (renderedUtteranceIds.has(uid)) return;
    renderedUtteranceIds.add(uid);

    if (voicePartialCard) voicePartialCard.classList.add('hidden');
    if (voicePartialText) voicePartialText.textContent = '';

    const item = {
      utteranceId: uid,
      direction: payload.direction === 'zh-ru' ? 'zh-ru' : 'ru-zh',
      asrLang: payload.asrLang || (payload.direction === 'zh-ru' ? 'zh' : 'ru'),
      sourceText: text,
      translating: true,
      translationText: '',
      translationError: '',
    };
    utterances.unshift(item);
    if (utterances.length > 40) utterances.length = 40;
    renderUtteranceFeed();
    translateRecognizedSegment(item);
  }

  async function refreshStatus() {
    try {
      voiceStatus = await invoke('get_voice_status');
      listening = Boolean(voiceStatus?.runtime?.listening);
      renderReadinessAndControls();
      renderVoiceModelCards();
    } catch (e) {
      showDiagnostic(`状态检查失败: ${e}`);
    }
  }

  function showWorkspace(fromPopstate = false) {
    if (!voiceView) return;
    hidePopover();
    window.__hyPhotoDoc?.showDictionary?.();
    isWorkspaceActive = true;
    document.body.classList.add('voice-workspace-active');
    dictView?.classList.add('hidden');
    photoView?.classList.add('hidden');
    docView?.classList.add('hidden');
    voiceView.classList.remove('hidden');
    voiceOpenBtn?.classList.add('active');
    voiceOpenBtn?.setAttribute('aria-pressed', 'true');

    if (!fromPopstate && isMobilePlatform) {
      try {
        if (window.history?.state?.hyLayer !== 'voice') {
          window.history.pushState({ hyLayer: 'voice' }, '');
        }
      } catch (_) {}
    }
    refreshStatus();
  }

  function hideWorkspace(releaseNative = false) {
    if (!isWorkspaceActive) return;
    isWorkspaceActive = false;
    document.body.classList.remove('voice-workspace-active');
    voiceView?.classList.add('hidden');
    voiceOpenBtn?.classList.remove('active');
    voiceOpenBtn?.setAttribute('aria-pressed', 'false');
    if (listening) {
      listening = false;
      invoke('voice_stop_listening').catch(() => {});
    }
    if (releaseNative) {
      invoke('voice_release_resources').catch(() => {});
    }
    renderReadinessAndControls();
  }

  function showDictionary() {
    hideWorkspace(true);
    dictView?.classList.remove('hidden');
  }

  async function ensureMicPermission() {
    const st = await invoke('voice_permission_status');
    if (st?.granted) return true;
    const req = await invoke('request_voice_permission');
    if (req?.granted) {
      permDeniedOnce = false;
      await refreshStatus();
      return true;
    }
    permDeniedOnce = true;
    await refreshStatus();
    return false;
  }

  async function toggleListening() {
    if (starting) return;
    if (listening) {
      starting = true;
      setStagePill('recognizing');
      renderReadinessAndControls();
      try {
        voiceStatus = await invoke('voice_stop_listening');
        listening = false;
        stopTimer();
        resetLevelMeter();
        setStagePill('idle');
      } catch (e) {
        showDiagnostic(`停止录音失败: ${e}`);
      } finally {
        starting = false;
        if (voicePartialCard) voicePartialCard.classList.add('hidden');
        renderReadinessAndControls();
      }
      return;
    }

    clearDiagnostic();
    starting = true;
    setStagePill('recognizing');
    renderReadinessAndControls();

    try {
      const granted = await ensureMicPermission();
      if (!granted) {
        setStagePill('idle');
        showDiagnostic('未授予麦克风权限，请先开启后再试');
        return;
      }
      voiceStatus = await invoke('voice_start_listening', {
        direction,
        enablePreview: true,
      });
      listening = true;
      startTimer(0);
      setStagePill('listening');
    } catch (e) {
      listening = false;
      stopTimer();
      setStagePill('idle');
      showDiagnostic(`启动失败: ${e}`);
    } finally {
      starting = false;
      renderReadinessAndControls();
    }
  }

  async function switchDirection(nextDir) {
    const normalized = nextDir === 'zh-ru' ? 'zh-ru' : 'ru-zh';
    if (normalized === direction) return;
    const wasListening = listening;
    if (wasListening) {
      await toggleListening();
    }
    direction = normalized;
    localStorage.setItem('hy_voice_direction', direction);
    syncDirectionButtons();
    if (wasListening && currentReadiness()?.ready) {
      await toggleListening();
    }
  }

  // =========================================================================
  // Settings -> Translation -> Offline Voice Model Cards
  // =========================================================================
  function renderVoiceModelCards() {
    if (!voiceModelsList || !voiceStatus) return;
    voiceModelsList.replaceChildren();

    for (const m of voiceStatus.models || []) {
      const jobKey = `voice-model:${m.id}`;
      const job = installJob?.(jobKey);
      const prog = voiceModelProgress.get(m.id);
      const err = voiceModelErrors.get(m.id);

      const row = document.createElement('div');
      row.className = 'setting-row voice-model-row';

      const labelWrap = document.createElement('div');
      labelWrap.className = 'setting-label';

      const titleLine = document.createElement('div');
      titleLine.textContent = `${m.name} `;

      const pill = document.createElement('span');
      pill.className = 'status-pill';
      if (job) {
        if (job.state === 'queued') pill.textContent = `Queued #${job.position}`;
        else if (job.state === 'cancelling') pill.textContent = 'Cancelling…';
        else if (prog?.stage === 'verifying') pill.textContent = 'Verifying SHA-256…';
        else if (prog?.stage === 'extracting') pill.textContent = 'Extracting…';
        else if (typeof prog?.percent === 'number') pill.textContent = `Downloading ${Math.round(prog.percent)}%`;
        else pill.textContent = 'Installing…';
      } else if (err) {
        pill.textContent = err.toLowerCase().includes('cancelled') ? 'Cancelled' : 'Failed';
      } else if (m.installed) {
        pill.textContent = 'Installed ✓';
      } else {
        pill.textContent = 'Not Installed';
      }
      titleLine.append(pill);
      labelWrap.append(titleLine);

      const detail = document.createElement('div');
      detail.className = 'settings-hint';
      if (job) {
        detail.textContent = job.state === 'queued'
          ? 'Waiting for earlier installs…'
          : (job.state === 'cancelling' ? 'Stopping download and cleaning up…' : (prog?.message || 'Preparing download…'));
      } else if (err) {
        detail.textContent = err;
      } else {
        detail.textContent = m.detail || '';
      }
      labelWrap.append(detail);

      if (job && job.state !== 'queued') {
        const pWrap = document.createElement('div');
        pWrap.className = 'offline-progress-wrap';
        pWrap.setAttribute('role', 'progressbar');
        const pBar = document.createElement('div');
        pBar.className = 'offline-progress-bar';
        if (typeof prog?.percent === 'number' && Number.isFinite(prog.percent)) {
          const pct = Math.max(0, Math.min(100, Math.round(prog.percent)));
          pBar.style.width = `${pct}%`;
          pWrap.setAttribute('aria-valuenow', String(pct));
        } else {
          pBar.classList.add('indeterminate');
        }
        pWrap.append(pBar);
        labelWrap.append(pWrap);
      }

      const ctrl = document.createElement('div');
      ctrl.className = 'history-limit-ctrl';

      if (job) {
        const cancelBtn = document.createElement('button');
        cancelBtn.type = 'button';
        cancelBtn.className = 'btn-sm pack-cancel-btn';
        cancelBtn.disabled = job.state === 'cancelling';
        cancelBtn.textContent = job.state === 'cancelling' ? 'Cancelling…' : 'Cancel';
        cancelBtn.addEventListener('click', () => {
          cancelInstall?.(jobKey).catch((e) => {
            voiceModelErrors.set(m.id, `Cancel failed: ${e}`);
            renderVoiceModelCards();
          });
        });
        ctrl.append(cancelBtn);
      } else if (m.installed) {
        const removeBtn = document.createElement('button');
        removeBtn.type = 'button';
        removeBtn.textContent = 'Remove';
        removeBtn.addEventListener('click', async () => {
          removeBtn.disabled = true;
          try {
            voiceStatus = await invoke('remove_voice_model', { modelId: m.id });
            voiceModelErrors.delete(m.id);
            renderReadinessAndControls();
            renderVoiceModelCards();
          } catch (e) {
            voiceModelErrors.set(m.id, String(e));
            renderVoiceModelCards();
          }
        });
        ctrl.append(removeBtn);
      } else {
        const installBtn = document.createElement('button');
        installBtn.type = 'button';
        installBtn.className = 'btn-primary';
        installBtn.textContent = 'Install';
        installBtn.addEventListener('click', () => queueVoiceModelInstall(m.id));
        ctrl.append(installBtn);
      }

      row.append(labelWrap, ctrl);
      voiceModelsList.append(row);
    }

    if (voiceModelsSummary && voiceStatus) {
      const ruOk = voiceStatus.ru_zh?.ready ? 'RU→ZH Ready ✓' : 'RU→ZH Needs Packs';
      const zhOk = voiceStatus.zh_ru?.ready ? 'ZH→RU Ready ✓' : 'ZH→RU Needs Packs';
      voiceModelsSummary.textContent = `${ruOk} · ${zhOk}. SHA-256 verified on-demand models.`;
    }
  }

  function queueVoiceModelInstall(modelId) {
    voiceModelErrors.delete(modelId);
    voiceModelProgress.delete(modelId);
    queueInstall?.({
      key: `voice-model:${modelId}`,
      onChange: renderVoiceModelCards,
      run: () => invoke('install_voice_model', { modelId }),
      cancel: () => invoke('cancel_voice_model_install', { modelId }),
      onFinish(error, result) {
        voiceModelProgress.delete(modelId);
        if (error) {
          voiceModelErrors.set(modelId, String(error));
        } else {
          voiceModelErrors.delete(modelId);
          voiceStatus = result;
        }
        renderReadinessAndControls();
        renderVoiceModelCards();
      },
    });
  }

  function renderVoiceImportJob() {
    const job = installJob?.('voice-model-import');
    voiceModelImportBtn?.classList.toggle('hidden', Boolean(job));
    voiceModelImportCancelBtn?.classList.toggle('hidden', !job);
    if (voiceModelImportCancelBtn) {
      voiceModelImportCancelBtn.disabled = job?.state === 'cancelling';
      voiceModelImportCancelBtn.textContent = job?.state === 'cancelling' ? 'Cancelling…' : 'Cancel';
    }
    if (job && voiceModelImportMsg) {
      voiceModelImportMsg.textContent = job.state === 'queued'
        ? `Queued #${job.position}: ${job.fileName}`
        : (job.state === 'cancelling'
          ? 'Cancelling voice model import…'
          : `Verifying SHA-256 & extracting ${job.fileName}…`);
    }
  }

  voiceModelImportBtn?.addEventListener('click', async () => {
    const openDialog = window.__TAURI__?.dialog?.open;
    if (!openDialog) {
      if (voiceModelImportMsg) voiceModelImportMsg.textContent = 'File dialog unavailable.';
      return;
    }
    const opts = isMobilePlatform
      ? { multiple: false, title: 'Select Sherpa-ONNX .tar.bz2 or silero_vad.onnx' }
      : {
          multiple: false,
          title: 'Select Sherpa-ONNX .tar.bz2 or silero_vad.onnx',
          filters: [{ name: 'Voice Model', extensions: ['bz2', 'gz', 'onnx'] }],
        };
    let picked;
    try {
      picked = await openDialog(opts);
    } catch (e) {
      if (voiceModelImportMsg) voiceModelImportMsg.textContent = `Picker error: ${e}`;
      return;
    }
    const path = Array.isArray(picked) ? picked[0] : picked;
    if (!path) return;
    const fileName = String(path).split(/[\\/]/).pop() || 'voice-model';
    queueInstall?.({
      key: 'voice-model-import',
      fileName,
      onChange: renderVoiceImportJob,
      run: () => invoke('import_voice_model', { path: String(path), expectedModelId: null }),
      cancel: () => invoke('cancel_voice_model_import'),
      onFinish(error, res) {
        if (error) {
          if (voiceModelImportMsg) {
            voiceModelImportMsg.textContent = String(error).toLowerCase().includes('cancelled')
              ? 'Voice model import cancelled.'
              : `Import failed: ${error}`;
          }
        } else {
          if (res?.status) voiceStatus = res.status;
          renderReadinessAndControls();
          renderVoiceModelCards();
          if (voiceModelImportMsg) {
            voiceModelImportMsg.textContent = `Imported ${res?.model_id || 'voice model'} offline (SHA-256 verified) ✓`;
          }
        }
      },
    });
  });

  voiceModelImportCancelBtn?.addEventListener('click', () => {
    cancelInstall?.('voice-model-import').catch((e) => {
      if (voiceModelImportMsg) voiceModelImportMsg.textContent = `Cancel failed: ${e}`;
    });
  });

  // Event wiring
  voiceOpenBtn?.addEventListener('click', () => {
    if (isWorkspaceActive) showDictionary();
    else showWorkspace();
  });
  voiceBackBtn?.addEventListener('click', showDictionary);
  voicePacksBtn?.addEventListener('click', () => openSettings?.('translation'));
  voiceDirToggle?.addEventListener('click', (ev) => {
    const btn = ev.target.closest('.voice-dir-btn');
    if (!btn) return;
    switchDirection(btn.dataset.voiceDir);
  });
  voiceOpenSettingsBtn?.addEventListener('click', () => openSettings?.('translation'));
  voiceGrantPermBtn?.addEventListener('click', () => { ensureMicPermission(); });
  voiceOpenAppSettingsBtn?.addEventListener('click', () => {
    invoke('open_android_app_settings').catch(() => {});
  });
  voiceDiagDismissBtn?.addEventListener('click', clearDiagnostic);
  voiceMicBtn?.addEventListener('click', toggleListening);
  voiceClearBtn?.addEventListener('click', () => {
    utterances = [];
    renderedUtteranceIds.clear();
    clearDiagnostic();
    if (voicePartialCard) voicePartialCard.classList.add('hidden');
    renderUtteranceFeed();
  });

  if (window.__TAURI__?.event?.listen) {
    window.__TAURI__.event.listen('hy-voice-event', ({ payload }) => {
      if (!payload || typeof payload !== 'object') return;
      liveEventsReceived += 1;
      if (payload.type === 'state') {
        listening = payload.state === 'listening';
        if (listening) {
          startTimer(payload.elapsedMs || 0);
          setStagePill('listening');
        } else {
          stopTimer();
          if (voicePartialCard) voicePartialCard.classList.add('hidden');
          if (currentStage !== 'translating') setStagePill('idle');
        }
        renderReadinessAndControls();
      } else if (payload.type === 'stage') {
        if (payload.stage === 'recognizing') {
          setStagePill('recognizing');
        }
      } else if (payload.type === 'vad') {
        const sp = Boolean(payload.speaking);
        if (listening) {
          setStagePill(sp ? 'speech' : 'listening');
          if (typeof payload.elapsedMs === 'number' && voiceTimerEl) {
            voiceTimerEl.textContent = formatTimer(payload.elapsedMs);
          }
        }
        updateLevelMeter(payload.level, sp);
      } else if (payload.type === 'partial') {
        const text = String(payload.text || '').trim();
        if (text && voicePartialCard && voicePartialText) {
          voicePartialCard.classList.remove('hidden');
          voicePartialText.textContent = text;
        }
      } else if (payload.type === 'segment') {
        clearDiagnostic();
        handleSegmentEvent(payload);
      } else if (payload.type === 'diagnostic') {
        if (payload.code !== 'source_switched') {
          showDiagnostic(payload.message || '未检测到有效人声，请靠近麦克风重试');
        }
      } else if (payload.type === 'error') {
        showDiagnostic(String(payload.message || '语音识别出错'));
      }
    });

    window.__TAURI__.event.listen('voice-model-progress', ({ payload }) => {
      if (!payload || typeof payload !== 'object' || !payload.model_id) return;
      voiceModelProgress.set(payload.model_id, payload);
      renderVoiceModelCards();
    });
  }

  function syncPlatformInfo(info) {
    if (!info) return;
    isMobilePlatform = Boolean(info.is_mobile);
    supportsOfflineVoice = Boolean(info.supports_offline_voice);
    document.body.classList.toggle('has-offline-voice', supportsOfflineVoice);
    voiceOpenBtn?.classList.toggle('hidden', !supportsOfflineVoice);
    voiceModelsGroup?.classList.toggle('hidden', !supportsOfflineVoice);
    if (voiceEmptyTitle && !supportsOfflineVoice) {
      voiceEmptyTitle.textContent = '离线语音翻译仅在 Android 上可用';
    }
    if (supportsOfflineVoice) {
      refreshStatus();
    }
  }

  // Debug-only WAV injection bridge for deterministic Android AVD end-to-end verification.
  async function runDebugWavTest(wavPath, dirOverride) {
    const targetDir = dirOverride === 'zh-ru' ? 'zh-ru' : (dirOverride === 'ru-zh' ? 'ru-zh' : direction);
    if (targetDir !== direction) {
      direction = targetDir;
      syncDirectionButtons();
    }
    if (!isWorkspaceActive) showWorkspace(true);
    const res = await invoke('voice_inject_wav_test', {
      wavPath: String(wavPath),
      direction: targetDir,
    });
    for (const seg of res?.segments || []) {
      const uid = Number(seg.utterance_id || Date.now());
      if (renderedUtteranceIds.has(uid)) continue;
      renderedUtteranceIds.add(uid);
      utterances.unshift({
        utteranceId: uid,
        direction: seg.direction || targetDir,
        asrLang: seg.asr_lang || (targetDir === 'zh-ru' ? 'zh' : 'ru'),
        sourceText: seg.text || '',
        translating: false,
        translationText: seg.translation?.translation || '',
        translationError: seg.translation_error || '',
      });
    }
    renderUtteranceFeed();
    await refreshStatus();
    return res;
  }

  syncDirectionButtons();
  const initialInfo = ui.getPlatformInfo?.();
  if (initialInfo && initialInfo.os) {
    syncPlatformInfo(initialInfo);
  }

  window.__hyVoice = {
    syncPlatformInfo,
    refreshStatus,
    showWorkspace,
    hideWorkspace,
    showDictionary,
    isActive: () => isWorkspaceActive,
    runDebugWavTest,
    getUtterances: () => utterances,
    getTelemetryStats: () => ({
      liveEventsReceived,
      lastLiveLevel,
      currentStage,
      listening,
      diagnosticVisible: Boolean(voiceDiagBar && !voiceDiagBar.classList.contains('hidden')),
      diagnosticText: voiceDiagText?.textContent || '',
    }),
  };
})();
