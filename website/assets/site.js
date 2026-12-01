(function () {
  var button = document.getElementById("theme-toggle");
  if (!button) return;

  function currentTheme() {
    var attr = document.documentElement.getAttribute("data-theme");
    if (attr === "light" || attr === "dark") return attr;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
  }

  function apply(theme) {
    document.documentElement.setAttribute("data-theme", theme);
    button.setAttribute(
      "aria-label",
      theme === "dark" ? "Cambiar a tema claro" : "Cambiar a tema oscuro"
    );
    try {
      localStorage.setItem("crabmon-theme", theme);
    } catch (_) {}
  }

  button.addEventListener("click", function () {
    apply(currentTheme() === "dark" ? "light" : "dark");
  });
})();
