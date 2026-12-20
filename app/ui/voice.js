// Android Offline Real-Time Voice Translation Workspace (RU <-> ZH) & Settings Voice Model Manager
// Powered by Sherpa-ONNX (Silero VAD + GigaAM v2 RU / SenseVoice ZH int8) + Argos CTranslate2.
// Security rule: zero innerHTML anywhere; all DOM nodes created via createElement + textContent.

(function initOfflineVoiceWorkspace() {
  const ui = window.__hyUi;
  if (!ui) return;

  const {
    invoke,
    copyText,
    appendClickableText,
    hidePopover,
    openSettings,
    openInNewTab,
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
  const voiceEngineBadge = document.getElementById('voice-engine-badge');
  const voiceDirToggle = document.getElementById('voice-direction-toggle');
  const voiceSwapDirBtn = document.getElementById('voice-swap-dir');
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
  const voiceRecDot = document.getElementById('voice-rec-dot');
  const voiceVadPill = document.getElementById('voice-vad-pill');
  const voiceTimerEl = document.getElementById('voice-timer');
  const voiceLevelLabel = document.getElementById('voice-level-label');
  const voiceStatusText = document.getElementById('voice-status-text');
  const voiceMeterBarsWrap = document.getElementById('voice-meter-bars');
  const voiceLevelBar = document.getElementById('voice-level-bar');
  const voicePartialCard = document.getElementById('voice-partial-card');
  const voicePartialDir = document.getElementById('voice-partial-dir');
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

  const METER_BAR_COUNT = 12;
  const meterBars = [];
  const meterHistory = new Array(METER_BAR_COUNT).fill(0);

  if (voiceMeterBarsWrap) {
    voiceMeterBarsWrap.replaceChildren();
    for (let i = 0; i < METER_BAR_COUNT; i++) {
      const bar = document.createElement('div');
      bar.className = 'voice-meter-bar';
      voiceMeterBarsWrap.append(bar);
      meterBars.push(bar);
    }
  }

  function formatTimer(ms) {
    const totalSec = Math.max(0, Math.floor(ms / 1000));
    const mm = String(Math.floor(totalSec / 60)).padStart(2, '0');
    const ss = String(totalSec % 60).padStart(2, '0');
    return `${mm}:${ss}`;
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
    lastLiveLevel = clamped;
    const pct = Math.round(clamped * 100);
    if (voiceLevelBar) {
      voiceLevelBar.style.width = `${pct}%`;
    }
    if (voiceLevelLabel) {
      voiceLevelLabel.textContent = listening || pct > 0
        ? (pct < 2 ? '输入 0%（静音）' : `音量 ${pct}%`)
        : '';
    }
    meterHistory.shift();
    meterHistory.push(clamped);
    for (let i = 0; i < meterBars.length; i++) {
      const val = meterHistory[i];
      const h = Math.max(14, Math.min(100, Math.round(14 + val * 86)));
      const bar = meterBars[i];
      bar.style.height = `${h}%`;
      bar.classList.toggle('speech', Boolean(isSpeech) && val >= 0.08);
      bar.classList.toggle('active', !isSpeech && val >= 0.04);
    }
  }

  function resetLevelMeter() {
    meterHistory.fill(0);
    lastLiveLevel = 0;
    if (voiceLevelBar) voiceLevelBar.style.width = '0%';
    if (voiceLevelLabel) voiceLevelLabel.textContent = '';
    for (const bar of meterBars) {
      bar.style.height = '14%';
      bar.classList.remove('active', 'speech');
    }
  }

  function setStagePill(stage) {
    currentStage = stage;
    if (!voiceVadPill) return;
    voiceVadPill.classList.remove('voice-pill-live', 'voice-pill-speech', 'voice-pill-busy');
    if (stage === 'listening') {
      voiceVadPill.textContent = '正在监听（请说话）';
      voiceVadPill.classList.add('voice-pill-live');
    } else if (stage === 'speech') {
      voiceVadPill.textContent = '已检测到人声';
      voiceVadPill.classList.add('voice-pill-speech');
    } else if (stage === 'recognizing') {
      voiceVadPill.textContent = '离线识别中…';
      voiceVadPill.classList.add('voice-pill-busy');
    } else if (stage === 'translating') {
      voiceVadPill.textContent = '离线翻译中…';
      voiceVadPill.classList.add('voice-pill-busy');
    } else {
      voiceVadPill.textContent = '待机 Idle';
    }
  }

  function showDiagnostic(message, isWarning = true) {
    if (!voiceDiagBar || !voiceDiagText) return;
    const text = String(message || '').trim();
    if (!text) {
      voiceDiagBar.classList.add('hidden');
      return;
    }
    voiceDiagText.textContent = text;
    voiceDiagBar.classList.toggle('voice-banner-warn', isWarning);
    voiceDiagBar.classList.remove('hidden');
  }

  function clearDiagnostic() {
    if (voiceDiagBar) voiceDiagBar.classList.add('hidden');
    if (voiceDiagText) voiceDiagText.textContent = '';
  }

  const voiceModelProgress = new Map();
  const voiceModelErrors = new Map();
  const renderedUtteranceIds = new Set();

  function dirLabel(dir) {
    return dir === 'zh-ru' ? 'ZH → RU' : 'RU → ZH';
  }

  function targetLangFor(dir) {
    return dir === 'zh-ru' ? 'ru' : 'zh';
  }

  function syncDirectionButtons() {
    if (!voiceDirToggle) return;
    voiceDirToggle.querySelectorAll('.tr-seg-btn').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.voiceDir === direction);
    });
    if (voicePartialDir) voicePartialDir.textContent = dirLabel(direction);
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

    if (voiceEngineBadge) {
      voiceEngineBadge.textContent = sherpaAvailable
        ? 'Sherpa-ONNX · Argos Offline'
        : 'Voice Runtime Unavailable';
    }

    if (voiceReadinessBar && voiceReadinessText) {
      if (!voiceStatus) {
        voiceReadinessBar.classList.add('hidden');
      } else if (!sherpaAvailable) {
        voiceReadinessBar.classList.remove('hidden');
        voiceReadinessBar.classList.add('voice-banner-warn');
        voiceReadinessText.textContent =
          'Sherpa-ONNX native voice library is not bundled in this build.';
      } else if (readiness && !readiness.ready) {
        voiceReadinessBar.classList.remove('hidden');
        voiceReadinessBar.classList.add('voice-banner-warn');
        voiceReadinessText.textContent = `${dirLabel(direction)}: ${readiness.detail}`;
      } else if (readiness && readiness.ready) {
        voiceReadinessBar.classList.remove('hidden');
        voiceReadinessBar.classList.remove('voice-banner-warn');
        voiceReadinessText.textContent = `${dirLabel(direction)}: ${readiness.detail}`;
      }
    }

    if (voicePermBar && voicePermText && voiceGrantPermBtn && voiceOpenAppSettingsBtn) {
      if (supportsOfflineVoice && voiceStatus && !permGranted) {
        voicePermBar.classList.remove('hidden');
        voicePermText.textContent = permDeniedOnce
          ? 'Microphone access was denied. Grant Microphone permission in Android App Settings to enable live speech capture.'
          : 'Microphone permission (RECORD_AUDIO) is required for offline speech capture.';
        voiceOpenAppSettingsBtn.classList.toggle('hidden', !permDeniedOnce);
      } else {
        voicePermBar.classList.add('hidden');
      }
    }

    if (voiceMicBtn) {
      const canStart = supportsOfflineVoice && sherpaAvailable && Boolean(readiness?.ready);
      voiceMicBtn.disabled = starting || (!listening && !canStart);
      voiceMicBtn.classList.toggle('voice-mic-active', listening);
      voiceMicBtn.setAttribute('aria-pressed', listening ? 'true' : 'false');
      if (starting) {
        voiceMicBtn.textContent = 'Loading Offline ASR…';
      } else if (listening) {
        voiceMicBtn.textContent = `Stop Listening 停止 (${dirLabel(direction)})`;
      } else {
        voiceMicBtn.textContent = `Start Listening 开始 (${dirLabel(direction)})`;
      }
    }

    if (voiceVadPill && !listening && !starting && currentStage !== 'translating' && currentStage !== 'recognizing') {
      setStagePill('idle');
    }
    if (!listening && !starting) {
      stopTimer();
      resetLevelMeter();
    }
  }

  function renderUtteranceFeed() {
    if (!voiceFeed || !voiceEmpty) return;
    voiceEmpty.classList.toggle('hidden', utterances.length > 0);
    voiceFeed.replaceChildren();

    for (const item of utterances) {
      const card = document.createElement('article');
      card.className = 'voice-card';
      card.dataset.utteranceId = String(item.utteranceId);

      const head = document.createElement('div');
      head.className = 'voice-card-meta';

      const dirPill = document.createElement('span');
      dirPill.className = 'status-pill';
      dirPill.textContent = dirLabel(item.direction);
      head.append(dirPill);

      const meta = document.createElement('span');
      meta.className = 'settings-hint';
      const sec = item.durationMs ? `${(item.durationMs / 1000).toFixed(1)}s` : '';
      const providerTag = item.provider
        ? `${item.provider} · ${item.network || 'offline'}`
        : (item.translating ? 'translating offline…' : 'offline');
      meta.textContent = [sec, providerTag].filter(Boolean).join(' · ');
      head.append(meta);
      card.append(head);

      const srcBlock = document.createElement('div');
      srcBlock.className = 'voice-src-text';
      appendClickableText(srcBlock, item.sourceText || '');
      card.append(srcBlock);

      const trBlock = document.createElement('div');
      trBlock.className = 'voice-tr-text';
      if (item.translating) {
        trBlock.classList.add('voice-tr-pending');
        trBlock.textContent = 'Translating offline…';
      } else if (item.translationError) {
        trBlock.classList.add('voice-tr-error');
        trBlock.textContent = item.translationError;
      } else {
        appendClickableText(trBlock, item.translationText || '');
      }
      card.append(trBlock);

      if (item.ttsMessage) {
        const ttsNote = document.createElement('div');
        ttsNote.className = 'settings-hint voice-tts-note';
        ttsNote.textContent = item.ttsMessage;
        card.append(ttsNote);
      }

      const actions = document.createElement('div');
      actions.className = 'voice-card-actions';

      if (item.translationText) {
        const speakBtn = document.createElement('button');
        speakBtn.type = 'button';
        speakBtn.className = 'btn-sm';
        speakBtn.textContent = '🔊 Read Aloud';
        speakBtn.addEventListener('click', async () => {
          item.ttsMessage = '';
          try {
            const out = await invoke('voice_speak_text', {
              text: item.translationText,
              lang: targetLangFor(item.direction),
            });
            if (!out?.ok) {
              item.ttsMessage = out?.message || 'System TTS voice unavailable on this device.';
              renderUtteranceFeed();
            }
          } catch (e) {
            item.ttsMessage = `TTS failed: ${e}`;
            renderUtteranceFeed();
          }
        });
        actions.append(speakBtn);

        const copyTrBtn = document.createElement('button');
        copyTrBtn.type = 'button';
        copyTrBtn.className = 'btn-sm';
        copyTrBtn.textContent = 'Copy Translation';
        copyTrBtn.addEventListener('click', async () => {
          const ok = await copyText(item.translationText);
          copyTrBtn.textContent = ok ? 'Copied ✓' : 'Copy Failed';
          setTimeout(() => { copyTrBtn.textContent = 'Copy Translation'; }, 1400);
        });
        actions.append(copyTrBtn);
      }

      const copySrcBtn = document.createElement('button');
      copySrcBtn.type = 'button';
      copySrcBtn.className = 'btn-sm';
      copySrcBtn.textContent = 'Copy Source';
      copySrcBtn.addEventListener('click', async () => {
        const ok = await copyText(item.sourceText);
        copySrcBtn.textContent = ok ? 'Copied ✓' : 'Copy Failed';
        setTimeout(() => { copySrcBtn.textContent = 'Copy Source'; }, 1400);
      });
      actions.append(copySrcBtn);

      const lookupBtn = document.createElement('button');
      lookupBtn.type = 'button';
      lookupBtn.className = 'btn-sm';
      lookupBtn.textContent = 'Look Up';
      lookupBtn.addEventListener('click', () => {
        if (item.sourceText) {
          showDictionary();
          openInNewTab?.(item.sourceText);
        }
      });
      actions.append(lookupBtn);

      card.append(actions);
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
      item.provider = res?.provider || 'argos-ct2-android';
      item.network = res?.network || 'offline';
      item.translationError = item.translationText ? '' : (res?.message || 'Empty translation.');
    } catch (e) {
      item.translating = false;
      item.translationError = String(e);
      showDiagnostic(`离线翻译失败: ${e}`, true);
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
      durationMs: Number(payload.durationMs || 0),
      translating: true,
      translationText: '',
      translationError: '',
      provider: '',
      network: 'offline',
      ttsMessage: '',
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
      if (voiceStatusText) voiceStatusText.textContent = `Voice status error: ${e}`;
    }
  }

  function showWorkspace(fromPopstate = false) {
    if (!voiceView) return;
    hidePopover();
    window.__hyPhotoDoc?.showDictionary?.();
    isWorkspaceActive = true;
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
    voiceView?.classList.add('hidden');
    voiceOpenBtn?.classList.remove('active');
    voiceOpenBtn?.setAttribute('aria-pressed', 'false');
    if (listening) {
      listening = false;
      invoke('voice_stop_listening').catch(() => {});
    }
    invoke('voice_stop_speaking').catch(() => {});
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
      if (voiceStatusText) voiceStatusText.textContent = '正在结束录音并识别剩余语音…';
      renderReadinessAndControls();
      try {
        voiceStatus = await invoke('voice_stop_listening');
        listening = false;
        stopTimer();
        resetLevelMeter();
        setStagePill('idle');
        if (voiceStatusText) voiceStatusText.textContent = '已停止录音。离线模型就绪。';
      } catch (e) {
        showDiagnostic(`停止录音失败: ${e}`, true);
        if (voiceStatusText) voiceStatusText.textContent = `Stop failed: ${e}`;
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
    if (voiceStatusText) voiceStatusText.textContent = `正在检查麦克风权限并加载 ${dirLabel(direction)} 离线模型…`;
    renderReadinessAndControls();

    try {
      const granted = await ensureMicPermission();
      if (!granted) {
        setStagePill('idle');
        showDiagnostic('未授予麦克风权限（RECORD_AUDIO），请在系统弹窗或应用设置中开启。', true);
        if (voiceStatusText) voiceStatusText.textContent = 'Microphone permission is required for live capture.';
        return;
      }
      voiceStatus = await invoke('voice_start_listening', {
        direction,
        enablePreview: true,
      });
      listening = true;
      startTimer(0);
      setStagePill('listening');
      if (voiceStatusText) {
        voiceStatusText.textContent = `正在离线监听 (${dirLabel(direction)}) — 请自然说话，停顿约 0.7 秒或点“停止”即刻翻译。`;
      }
    } catch (e) {
      listening = false;
      stopTimer();
      setStagePill('idle');
      showDiagnostic(`启动离线语音失败: ${e}`, true);
      if (voiceStatusText) voiceStatusText.textContent = String(e);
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
      voiceModelsSummary.textContent = `${ruOk} · ${zhOk}. SHA-256 verified on-demand models (never bundled in APK).`;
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
  voiceDirToggle?.addEventListener('click', (ev) => {
    const btn = ev.target.closest('.tr-seg-btn');
    if (!btn) return;
    switchDirection(btn.dataset.voiceDir);
  });
  voiceSwapDirBtn?.addEventListener('click', () => {
    switchDirection(direction === 'ru-zh' ? 'zh-ru' : 'ru-zh');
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
          if (payload.audioSource && voiceStatusText) {
            const khz = payload.sampleRate ? `${Math.round(payload.sampleRate / 1000)}kHz` : '16kHz';
            voiceStatusText.textContent = `正在离线监听 (${dirLabel(direction)} · ${payload.audioSource} ${khz})`;
          }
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
        const isWarn = payload.code !== 'source_switched';
        showDiagnostic(payload.message || '未检测到有效人声，请靠近麦克风重试', isWarn);
        if (voiceStatusText && payload.message) {
          voiceStatusText.textContent = String(payload.message);
        }
      } else if (payload.type === 'error') {
        showDiagnostic(String(payload.message || 'Voice error'), true);
        if (voiceStatusText) voiceStatusText.textContent = String(payload.message || 'Voice error');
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
      voiceEmptyTitle.textContent = 'Offline voice translation is available on Android.';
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
        durationMs: Number(seg.duration_ms || 0),
        translating: false,
        translationText: seg.translation?.translation || '',
        translationError: seg.translation_error || '',
        provider: seg.translation?.provider || 'argos-ct2-android',
        network: seg.translation?.network || 'offline',
        ttsMessage: '',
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
