(() => {
    if (window.__liquidbounceWry) return;
    window.__liquidbounceWry = true;

    const post = (message) => {
        try {
            window.ipc.postMessage(JSON.stringify(message));
        } catch (_) {}
    };
    const format = (values) => values.map((value) => {
        if (typeof value === 'string') return value;
        if (value instanceof Error) return value.stack || String(value);
        try { return JSON.stringify(value); } catch (_) { return String(value); }
    }).join(' ');

    for (const level of ['debug', 'log', 'info', 'warn', 'error']) {
        const original = console[level];
        console[level] = function (...values) {
            post({ type: 'console', level, text: format(values) });
            return original.apply(this, values);
        };
    }
    addEventListener('error', (event) =>
        post({ type: 'console', level: 'error',
            text: `${event.message} (${event.filename}:${event.lineno}:${event.colno})` }));
    addEventListener('unhandledrejection', (event) =>
        post({ type: 'console', level: 'error', text: 'Unhandled rejection: ' + format([event.reason]) }));

    const cursorOf = (element) => {
        if (!(element instanceof Element)) return 'default';
        const cursor = getComputedStyle(element).cursor;
        if (cursor && cursor !== 'auto') return cursor.split(',').pop().trim();
        if (element.closest('a[href]')) return 'pointer';
        if (element.isContentEditable || element.matches('textarea, input:not([type=button], [type=submit], [type=reset], [type=checkbox], [type=radio], [type=range], [type=color], [type=file])')) return 'text';
        return 'default';
    };
    // The page's own handlers still run; native menus can't be shown and would block the game on macOS
    addEventListener('contextmenu', (event) => event.preventDefault(), { capture: true });

    let pending = null;
    let drag = null;
    let over = null;
    const fire = (target, type, event) => target.dispatchEvent(new DragEvent(type, {
        bubbles: true, cancelable: true, composed: true, clientX: event.clientX, clientY: event.clientY,
        screenX: event.screenX, screenY: event.screenY, dataTransfer: drag.transfer
    }));
    addEventListener('dragstart', (event) => {
        if (event.isTrusted) {
            event.preventDefault();
            event.stopImmediatePropagation();
        }
    }, true);
    addEventListener('mousedown', (event) => {
        const source = event.button === 0 && event.target instanceof Element
            ? event.target.closest('[draggable="true"]') : null;
        pending = source && { source, x: event.clientX, y: event.clientY };
    }, true);
    addEventListener('mousemove', (event) => {
        if (pending && Math.hypot(event.clientX - pending.x, event.clientY - pending.y) > 4) {
            drag = { source: pending.source, transfer: new DataTransfer(), accepted: false };
            pending = null;
            if (!fire(drag.source, 'dragstart', event)) {
                drag = null;
            }
        }
        if (!drag) return;
        event.stopImmediatePropagation();
        fire(drag.source, 'drag', event);
        const target = document.elementFromPoint(event.clientX, event.clientY);
        if (target !== over) {
            if (target) fire(target, 'dragenter', event);
            if (over) fire(over, 'dragleave', event);
            over = target;
        }
        drag.accepted = over ? !fire(over, 'dragover', event) : false;
    }, true);
    addEventListener('mouseup', (event) => {
        pending = null;
        if (!drag) return;
        event.stopImmediatePropagation();
        if (over) fire(over, drag.accepted ? 'drop' : 'dragleave', event);
        fire(drag.source, 'dragend', event);
        drag = null;
        over = null;
    }, true);

    let cursor = 'default';
    addEventListener('mousemove', (event) => {
        const next = cursorOf(event.target);
        if (next !== cursor) {
            cursor = next;
            post({ type: 'cursor', cursor });
        }
    }, { capture: true, passive: true });
})();
