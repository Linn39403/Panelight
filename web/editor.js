"use strict";

const editor = {
  open() {
    const dialog = el("editDialog");
    if (dialog.open || !panels.length) return;
    const MAX_UNDO = 64;
    const HANDLES = ["n", "s", "e", "w", "nw", "ne", "sw", "se"];
    const undoStack = [], redoStack = [];
    let draft = panels.map(box => box.slice()), selected = index, axis = null, cut;
    let addMode = false, drawDrag = null, resizeDrag = null, suppressClick = false;
    const [, , width, height] = page;
    dialog.setAttribute("aria-labelledby", "editTitle");
    dialog.innerHTML = `
      <div class="edit-tools">
        <h2 id="editTitle">Edit panels</h2>
        <select id="editSelect" aria-label="Selected panel"></select>
        <div class="edit-pair">
          <button id="editUndo" title="Undo (Ctrl+Z)">Undo</button>
          <button id="editRedo" title="Redo (Ctrl+Shift+Z)">Redo</button>
        </div>
        <button id="editVertical">Split vertically</button>
        <button id="editHorizontal">Split horizontally</button>
        <button id="editAdd">Add panel</button>
        <button id="editDelete" title="Delete panel (Del)">Delete panel</button>
        <button id="editMerge">Merge with next</button>
        <div class="edit-pair">
          <button id="editEarlier">Earlier</button>
          <button id="editLater">Later</button>
        </div>
        <p id="editTip" aria-live="polite"></p>
        <button id="editReset">Reset to automatic</button>
        <div class="edit-pair">
          <button id="editSave">Save</button>
          <button id="editCancel">Cancel</button>
        </div>
      </div>
      <div class="edit-preview">
        <div id="editSheet">
          <img alt="" draggable="false">
          <div id="editBoxes" aria-hidden="true"></div>
          <div id="editLine" hidden></div>
          <div id="editNewBox" hidden></div>
        </div>
      </div>`;
    const sheet = el("editSheet"), line = el("editLine"), newBox = el("editNewBox"), list = el("editSelect");
    sheet.firstElementChild.src = art.firstChild.src;
    sheet.style.setProperty("--ratio", width / height);
    const snapshot = () => ({draft: draft.map(box => box.slice()), selected});
    function pushUndo() {
      undoStack.push(snapshot());
      if (undoStack.length > MAX_UNDO) undoStack.shift();
      redoStack.length = 0;
    }
    function applySnapshot(snap) {
      draft = snap.draft.map(box => box.slice());
      selected = Math.max(0, Math.min(snap.selected, draft.length - 1));
      axis = null;
      addMode = false;
      paint();
    }
    function undo() {
      if (!undoStack.length || drawDrag || resizeDrag) return;
      redoStack.push(snapshot());
      if (redoStack.length > MAX_UNDO) redoStack.shift();
      applySnapshot(undoStack.pop());
    }
    function redo() {
      if (!redoStack.length || drawDrag || resizeDrag) return;
      undoStack.push(snapshot());
      if (undoStack.length > MAX_UNDO) undoStack.shift();
      applySnapshot(redoStack.pop());
    }
    const place = (node, [l,t,r,b]) => Object.assign(node.style, {
      left: 100*l/width+"%", top: 100*t/height+"%",
      width: 100*(r-l)/width+"%", height: 100*(b-t)/height+"%"
    });
    function moveLine(at) {
      const box = draft[selected].slice();
      cut = Math.max(box[axis]+1, Math.min(Math.round(at), box[axis+2]-1));
      box[axis] = box[axis+2] = cut;
      place(line, box);
      sheet.setAttribute("aria-valuenow", cut);
    }
    function attachHandles(frame) {
      for (const dir of HANDLES) {
        const handle = document.createElement("span");
        handle.className = "edit-handle handle-" + dir;
        handle.dataset.dir = dir;
        handle.onclick = e => e.stopPropagation();
        handle.onpointerdown = e => {
          if (e.button !== 0 || axis !== null || addMode) return;
          e.stopPropagation();
          e.preventDefault();
          handle.setPointerCapture(e.pointerId);
          resizeDrag = {
            pointerId: e.pointerId,
            dir,
            frame,
            orig: draft[selected].slice(),
            start: point(e),
            pushed: false
          };
        };
        handle.onpointermove = e => {
          if (!resizeDrag || e.pointerId !== resizeDrag.pointerId) return;
          e.stopPropagation();
          const p = point(e), dx = p[0] - resizeDrag.start[0], dy = p[1] - resizeDrag.start[1];
          const [ol, ot, or, ob] = resizeDrag.orig;
          let nl = ol, nt = ot, nr = or, nb = ob;
          if (resizeDrag.dir.includes("w")) nl = Math.max(0, Math.min(Math.max(0, or - 8), Math.round(ol + dx)));
          if (resizeDrag.dir.includes("e")) nr = Math.min(width, Math.max(Math.min(width, ol + 8), Math.round(or + dx)));
          if (resizeDrag.dir.includes("n")) nt = Math.max(0, Math.min(Math.max(0, ob - 8), Math.round(ot + dy)));
          if (resizeDrag.dir.includes("s")) nb = Math.min(height, Math.max(Math.min(height, ot + 8), Math.round(ob + dy)));
          if (nl === draft[selected][0] && nt === draft[selected][1] && nr === draft[selected][2] && nb === draft[selected][3]) return;
          if (!resizeDrag.pushed) {
            pushUndo();
            resizeDrag.pushed = true;
          }
          draft[selected] = [nl, nt, nr, nb];
          place(resizeDrag.frame, draft[selected]);
        };
        const endResize = e => {
          if (!resizeDrag || e.pointerId !== resizeDrag.pointerId) return;
          e.stopPropagation();
          if (handle.hasPointerCapture(e.pointerId)) handle.releasePointerCapture(e.pointerId);
          const changed = resizeDrag.pushed;
          resizeDrag = null;
          suppressClick = true;
          if (changed) paint();
        };
        handle.onpointerup = endResize;
        handle.onpointercancel = endResize;
        frame.append(handle);
      }
    }
    function paint() {
      const box = draft[selected], last = selected === draft.length-1;
      list.replaceChildren(...draft.map((_, i) => new Option("Panel "+(i+1)+" of "+draft.length, i)));
      list.selectedIndex = selected;
      el("editUndo").disabled = !undoStack.length;
      el("editRedo").disabled = !redoStack.length;
      el("editEarlier").disabled = !selected;
      el("editLater").disabled = el("editMerge").disabled = last;
      el("editDelete").disabled = draft.length <= 1;
      el("editVertical").disabled = box[2]-box[0] < 2;
      el("editHorizontal").disabled = box[3]-box[1] < 2;
      el("editVertical").setAttribute("aria-pressed", axis === 0);
      el("editHorizontal").setAttribute("aria-pressed", axis === 1);
      el("editAdd").setAttribute("aria-pressed", addMode);
      el("editTip").textContent = addMode
        ? "Drag on the page to draw a new panel."
        : axis === null
          ? "Select a panel or drag its handles to resize."
          : "Choose where to split the gold panel.";
      el("editBoxes").replaceChildren(...draft.map((bounds, i) => {
        const frame = document.createElement("div");
        if (i === selected) {
          frame.className = "selected";
          if (axis === null && !addMode) attachHandles(frame);
        }
        frame.dataset.number = i+1;
        place(frame, bounds);
        return frame;
      }));
      line.hidden = axis === null;
      newBox.hidden = true;
      sheet.classList.toggle("adding", addMode);
      sheet.tabIndex = axis === null ? -1 : 0;
      if (axis === null) {
        for (const attr of ["role","aria-label","aria-orientation","aria-valuemin","aria-valuemax","aria-valuenow"]) {
          sheet.removeAttribute(attr);
        }
      } else {
        sheet.setAttribute("role", "slider");
        sheet.setAttribute("aria-label", "Cut position. Use arrows, then Enter to split.");
        sheet.setAttribute("aria-orientation", axis ? "vertical" : "horizontal");
        sheet.setAttribute("aria-valuemin", box[axis]+1);
        sheet.setAttribute("aria-valuemax", box[axis+2]-1);
        moveLine((box[axis]+box[axis+2])/2);
      }
    }
    function choose(i) {
      selected = i;
      axis = null;
      addMode = false;
      paint();
    }
    function split() {
      pushUndo();
      const first = draft[selected], second = first.slice();
      first[axis+2] = second[axis] = cut;
      draft.splice(selected + (rtl && axis === 0 ? 0 : 1), 0, second);
      choose(selected);
    }
    function removePanel() {
      if (draft.length <= 1 || drawDrag || resizeDrag) return;
      pushUndo();
      draft.splice(selected, 1);
      choose(Math.min(selected, draft.length - 1));
    }
    function point(e) {
      const rect = sheet.getBoundingClientRect();
      return [(e.clientX-rect.left)*width/rect.width, (e.clientY-rect.top)*height/rect.height];
    }
    const clampedPoint = e => {
      const [px, py] = point(e);
      return [Math.max(0, Math.min(width, Math.round(px))), Math.max(0, Math.min(height, Math.round(py)))];
    };
    const drawRect = (a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];
    const inside = ([x,y], [l,t,r,b]) => x >= l && x < r && y >= t && y < b;
    sheet.onpointerdown = e => {
      if (!addMode || e.button !== 0) return;
      e.preventDefault();
      sheet.setPointerCapture(e.pointerId);
      const start = clampedPoint(e);
      drawDrag = {pointerId: e.pointerId, start, current: start};
      place(newBox, drawRect(start, start));
      newBox.hidden = false;
    };
    sheet.onpointermove = e => {
      if (drawDrag && e.pointerId === drawDrag.pointerId) {
        drawDrag.current = clampedPoint(e);
        place(newBox, drawRect(drawDrag.start, drawDrag.current));
        return;
      }
      if (axis === null) return;
      const p = point(e);
      if (inside(p, draft[selected])) moveLine(p[axis]);
    };
    const finishDraw = (e, cancel) => {
      if (!drawDrag || e.pointerId !== drawDrag.pointerId) return;
      if (sheet.hasPointerCapture(e.pointerId)) sheet.releasePointerCapture(e.pointerId);
      const box = drawRect(drawDrag.start, cancel ? drawDrag.start : clampedPoint(e));
      drawDrag = null;
      newBox.hidden = true;
      suppressClick = true;
      if (!cancel && box[2] - box[0] >= 8 && box[3] - box[1] >= 8) {
        pushUndo();
        draft.splice(selected + 1, 0, box);
        choose(selected + 1);
      }
    };
    sheet.onpointerup = e => finishDraw(e, false);
    sheet.onpointercancel = e => finishDraw(e, true);
    sheet.onclick = e => {
      if (suppressClick) { suppressClick = false; return; }
      if (addMode) return;
      const p = point(e);
      if (axis !== null) {
        const box = draft[selected], at = Math.round(p[axis]);
        if (inside(p, box) && at > box[axis] && at < box[axis+2]) { moveLine(at); split(); }
        return;
      }
      // Repeated clicks reach enclosed panels after a merge.
      for (let step = 1; step <= draft.length; step++) {
        const i = (selected + step) % draft.length;
        if (inside(p, draft[i])) { choose(i); break; }
      }
    };
    sheet.onkeydown = e => {
      if (axis === null) return;
      const step = Math.max(1, Math.round((draft[selected][axis+2]-draft[selected][axis])/100));
      if (e.key === "Enter" || e.key === " ") split();
      else if (["ArrowLeft","ArrowUp"].includes(e.key)) moveLine(cut-step);
      else if (["ArrowRight","ArrowDown"].includes(e.key)) moveLine(cut+step);
      else return;
      e.preventDefault();
    };
    dialog.onkeydown = e => {
      const k = e.key.toLowerCase();
      if ((e.ctrlKey || e.metaKey) && !e.altKey) {
        if (k === "z") {
          e.preventDefault();
          if (e.shiftKey) redo(); else undo();
        } else if (k === "y") {
          e.preventDefault();
          redo();
        }
        return;
      }
      if (!e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "Delete" || e.key === "Backspace")) {
        if (e.target.matches("input, textarea")) return;
        if (draft.length > 1) {
          e.preventDefault();
          removePanel();
        }
      }
    };
    list.onchange = () => choose(list.selectedIndex);
    el("editUndo").onclick = undo;
    el("editRedo").onclick = redo;
    [el("editVertical"), el("editHorizontal")].forEach((button, i) => {
      button.onclick = e => {
        axis = axis === i ? null : i;
        if (axis !== null) addMode = false;
        paint();
        if (axis !== null && !e.detail) sheet.focus();
      };
    });
    el("editAdd").onclick = () => {
      addMode = !addMode;
      if (addMode) axis = null;
      paint();
    };
    el("editDelete").onclick = removePanel;
    el("editMerge").onclick = () => {
      pushUndo();
      const [l,t,r,b] = draft[selected], [x,y,u,v] = draft[selected+1];
      draft.splice(selected, 2, [Math.min(l,x),Math.min(t,y),Math.max(r,u),Math.max(b,v)]);
      choose(selected);
    };
    function move(to) {
      pushUndo();
      [draft[selected], draft[to]] = [draft[to], draft[selected]];
      choose(to);
    }
    el("editEarlier").onclick = () => move(selected-1);
    el("editLater").onclick = () => move(selected+1);
    el("editReset").onclick = () => {
      pushUndo();
      draft = automatic.map(box => box.slice());
      choose(0);
    };
    el("editSave").onclick = () => {
      const reset = draft.length === automatic.length &&
        draft.every((box, i) => box.every((n, j) => n === automatic[i][j]));
      dialog.close();
      applyEdits(reset ? null : draft, selected);
    };
    el("editCancel").onclick = () => dialog.close();
    dialog.onclose = () => { if (!dialog.open) dialog.replaceChildren(); };
    paint();
    dialog.showModal();
  }
};
