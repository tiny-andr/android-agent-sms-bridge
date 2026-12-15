/*
 * toast.js — renderer for the bottom-right SMS toast window.
 *
 * Rust owns the card stack and window geometry. This page only:
 *   · subscribes to `toast:update` and reconciles #stack (newest on top),
 *   · animates each card's progress bar and asks Rust to dismiss it when the
 *     bar's dwell time runs out (hover/focus pauses the bar in CSS),
 *   · forwards × clicks and card clicks to `toast_dismiss` / `toast_open`.
 * Incoming content is always written with textContent — never as HTML.
 */
(function () {
  'use strict';

  var tauri = window.__TAURI__;
  if (!tauri || !tauri.core || typeof tauri.core.invoke !== 'function' || !tauri.event) return;

  var invoke = tauri.core.invoke;
  var stack = document.getElementById('stack');
  if (!stack) return;

  // id -> { el, card }
  var live = new Map();

  var ICON_SMS =
    '<svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
    '<path d="M4 6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v8A2.5 2.5 0 0 1 17.5 17H10l-4.2 3.2c-.5.4-1.2.05-1.2-.58V6.5Z"/>' +
    '<path d="M8 9h8M8 12.5h5"/></svg>';

  var ICON_CLOSE =
    '<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true">' +
    '<path d="M6 6l12 12M18 6L6 18"/></svg>';

  function pad2(n) {
    return n < 10 ? '0' + n : String(n);
  }

  function formatTime(date) {
    if (!date) return '';
    var d = new Date(date);
    if (isNaN(d.getTime())) return '';
    return pad2(d.getHours()) + ':' + pad2(d.getMinutes());
  }

  function setCloseLabel(el, labels) {
    var label = (labels && labels.close) || 'Close';
    var btn = el.querySelector('.close');
    if (!btn) return;
    btn.setAttribute('aria-label', label);
    btn.title = label;
  }

  function dismiss(el, id) {
    if (!el || el.classList.contains('leaving')) return;
    el.classList.add('leaving');
    // Let the exit animation play before the card is dropped from the stack.
    setTimeout(function () {
      invoke('toast_dismiss', { id: id }).catch(function () {
        if (el.parentNode) el.parentNode.removeChild(el);
        live.delete(id);
      });
    }, 190);
  }

  function open(id) {
    invoke('toast_open', { id: id }).catch(function () {});
  }

  function createCard(card, labels) {
    var el = document.createElement('div');
    el.className = 'card';
    el.setAttribute('role', 'button');
    el.setAttribute('tabindex', '0');
    el.setAttribute('aria-label', card.title + ': ' + card.body);

    var icon = document.createElement('div');
    icon.className = 'icon';
    icon.innerHTML = ICON_SMS;

    var content = document.createElement('div');
    content.className = 'content';

    var head = document.createElement('div');
    head.className = 'head';

    var title = document.createElement('div');
    title.className = 'title';
    title.textContent = card.title;
    head.appendChild(title);

    var timeText = formatTime(card.date);
    if (timeText) {
      var time = document.createElement('div');
      time.className = 'time';
      time.textContent = timeText;
      head.appendChild(time);
    }

    var body = document.createElement('div');
    body.className = 'body';
    body.textContent = card.body;

    content.appendChild(head);
    content.appendChild(body);

    var close = document.createElement('button');
    close.type = 'button';
    close.className = 'close';
    close.tabIndex = -1;
    close.innerHTML = ICON_CLOSE;

    var bar = document.createElement('span');
    bar.className = 'bar';
    bar.style.animationDuration = (card.durationMs || 9000) + 'ms';

    el.appendChild(icon);
    el.appendChild(content);
    el.appendChild(close);
    el.appendChild(bar);
    setCloseLabel(el, labels);

    bar.addEventListener('animationend', function (evt) {
      if (evt.target !== bar) return;
      dismiss(el, card.id);
    });

    close.addEventListener('click', function (evt) {
      evt.stopPropagation();
      dismiss(el, card.id);
    });

    el.addEventListener('click', function () {
      open(card.id);
    });

    el.addEventListener('keydown', function (evt) {
      if (evt.key === 'Enter' || evt.key === ' ') {
        evt.preventDefault();
        open(card.id);
      }
    });

    return el;
  }

  function render(payload) {
    if (!payload) return;
    document.documentElement.setAttribute('data-theme', payload.theme === 'light' ? 'light' : 'dark');
    var labels = payload.labels || {};
    var cards = payload.cards || [];

    var wanted = new Set();
    for (var i = 0; i < cards.length; i++) wanted.add(cards[i].id);

    // Drop cards that are no longer in the Rust stack (dismissed/expired/open).
    live.forEach(function (entry, id) {
      if (!wanted.has(id)) {
        if (entry.el.parentNode) entry.el.parentNode.removeChild(entry.el);
        live.delete(id);
      }
    });

    // Reconcile DOM order with payload order (newest first). Existing cards
    // that are already in the right place are never moved, so adding a card
    // does not restart the others' dwell timers or entrance animations.
    var cursor = stack.firstChild;
    for (var j = 0; j < cards.length; j++) {
      var card = cards[j];
      var entry = live.get(card.id);
      var el;
      if (!entry) {
        el = createCard(card, labels);
        live.set(card.id, { el: el, card: card });
        stack.insertBefore(el, cursor);
        // `cursor` still points at the element that must follow the new one.
        continue;
      }
      el = entry.el;
      setCloseLabel(el, labels);
      if (el === cursor) {
        cursor = cursor.nextSibling;
      } else {
        stack.insertBefore(el, cursor);
      }
    }
  }

  function boot() {
    tauri.event
      .listen('toast:update', function (evt) {
        render(evt && evt.payload);
      })
      .then(function () {
        // Subscribed — Rust can now push the current stack.
        return invoke('toast_ready');
      })
      .catch(function (err) {
        if (window.console) console.error('[toast] init failed', err);
      });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})();
