(x, y, files) => {
    const transfer = new DataTransfer();
    for (const { name, data, lastModified } of files) {
        const bytes = Uint8Array.from(atob(data), (char) => char.charCodeAt(0));
        transfer.items.add(new File([bytes], name, { lastModified }));
    }
    const target = document.elementFromPoint(x, y) ?? document.documentElement;
    const init = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, dataTransfer: transfer };
    target.dispatchEvent(new DragEvent('dragenter', init));
    const accepted = !target.dispatchEvent(new DragEvent('dragover', init));
    target.dispatchEvent(new DragEvent(accepted ? 'drop' : 'dragleave', init));
}
