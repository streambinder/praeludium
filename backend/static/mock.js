// Mock setup: the sample count enables only in sample
// mode.
(() => {
  function init() {
    const count = document.querySelector('input[name="count"]');
    const sample = document.querySelector('input[name="mode"][value="sample"]');
    if (!count || !sample || count.dataset.mockInit) return;
    count.dataset.mockInit = "1";
    function sync() {
      count.disabled = !sample.checked;
    }
    document.querySelectorAll('input[name="mode"]').forEach((m) => {
      m.addEventListener("change", sync);
    });
    sync();
  }
  document.addEventListener("htmx:after:swap", init);
  init();
})();
