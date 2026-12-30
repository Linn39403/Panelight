"use strict";

const editor = {
  open() {
    const dialog = el("editDialog");
    if (dialog.open || !panels.length) return;
    let draft = panels.map(box => box.slice()), selected = index, axis = null, cut;
    const [, , width, height] = page;
    dialog.setAttribute("aria-labelledby", "editTitle");
    dialog.innerHTML = `
      <div class="edit-tools">
        <h2 id="editTitle">Edit panels</h2>
        <select id="editSelect" aria-label="Selected panel"></select>
        <button id="editVertical">Split vertically</button>
        <button id="editHorizontal">Split horizontally</button>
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
        </div>
      </div>`;
    const sheet = el("editSheet"), line = el("editLine"), list = el("editSelect");
    sheet.firstElementChild.src = art.firstChild.src;
    sheet.style.setProperty("--ratio", width / height);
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
    function paint() {
      const box = draft[selected], last = selected === draft.length-1;
      list.replaceChildren(...draft.map((_, i) => new Option("Panel "+(i+1)+" of "+draft.length, i)));
      list.selectedIndex = selected;
      el("editEarlier").disabled = !selected;
      el("editLater").disabled = el("editMerge").disabled = last;
      el("editVertical").disabled = box[2]-box[0] < 2;
      el("editHorizontal").disabled = box[3]-box[1] < 2;
      el("editVertical").setAttribute("aria-pressed", axis === 0);
      el("editHorizontal").setAttribute("aria-pressed", axis === 1);
      el("editTip").textContent = axis === null
        ? "Select a panel. Numbers show reading order."
        : "Choose where to split the gold panel.";
      el("editBoxes").replaceChildren(...draft.map((bounds, i) => {
        const frame = document.createElement("div");
        if (i === selected) frame.className = "selected";
        frame.dataset.number = i+1;
        place(frame, bounds);
        return frame;
      }));
      line.hidden = axis === null;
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
      paint();
    }
    function split() {
      const first = draft[selected], second = first.slice();
      first[axis+2] = second[axis] = cut;
      draft.splice(selected + (rtl && axis === 0 ? 0 : 1), 0, second);
      choose(selected);
    }
    function point(e) {
      const rect = sheet.getBoundingClientRect();
      return [(e.clientX-rect.left)*width/rect.width, (e.clientY-rect.top)*height/rect.height];
    }
    const inside = ([x,y], [l,t,r,b]) => x >= l && x < r && y >= t && y < b;
    sheet.onpointermove = e => {
      if (axis === null) return;
      const p = point(e);
      if (inside(p, draft[selected])) moveLine(p[axis]);
    };
    sheet.onclick = e => {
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
    list.onchange = () => choose(list.selectedIndex);
    [el("editVertical"), el("editHorizontal")].forEach((button, i) => {
      button.onclick = e => {
        axis = axis === i ? null : i;
        paint();
        if (axis !== null && !e.detail) sheet.focus();
      };
    });
    el("editMerge").onclick = () => {
      const [l,t,r,b] = draft[selected], [x,y,u,v] = draft[selected+1];
      draft.splice(selected, 2, [Math.min(l,x),Math.min(t,y),Math.max(r,u),Math.max(b,v)]);
      choose(selected);
    };
    function move(to) {
      [draft[selected], draft[to]] = [draft[to], draft[selected]];
      choose(to);
    }
    el("editEarlier").onclick = () => move(selected-1);
    el("editLater").onclick = () => move(selected+1);
    el("editReset").onclick = () => {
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
