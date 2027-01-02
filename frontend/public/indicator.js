// Called by the app. This page cannot call the app back.
function show(kind, text) {
  document.body.className = kind;
  document.getElementById('text').textContent = text;
}
