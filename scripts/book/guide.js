// A narrow table reads one row at a time. Keep its headers for screen readers.
for (const table of document.querySelectorAll("main table")) {
    const headers = Array.from(table.tHead?.rows[0]?.cells ?? []);
    if (!headers.length) continue;
    table.setAttribute("role", "table");
    for (const row of table.rows) {
        row.setAttribute("role", "row");
        for (const cell of row.cells) {
            if (cell.tagName === "TH") {
                cell.setAttribute("role", "columnheader");
                cell.scope = "col";
                continue;
            }
            cell.setAttribute("role", "cell");
            const heading = document.createElement("span");
            heading.className = "column-name";
            heading.setAttribute("aria-hidden", "true");
            heading.textContent = headers[cell.cellIndex].textContent;
            cell.prepend(heading);
        }
    }
    table.classList.add("responsive");
}

// mdBook manages sidebar visibility and aria-expanded from this checkbox.
const toggle = document.getElementById("mdbook-sidebar-toggle");
toggle?.addEventListener("click", () => {
    document.getElementById("mdbook-sidebar-toggle-anchor").click();
});

// Let keyboard users scroll wide code without adding stops for short examples.
const codeWidths = new ResizeObserver(entries => {
    for (const {target} of entries) {
        if (target.scrollWidth > target.clientWidth) {
            target.tabIndex = 0;
        } else {
            target.removeAttribute("tabindex");
        }
    }
});
for (const snippet of document.querySelectorAll("pre > code")) {
    codeWidths.observe(snippet);
}
