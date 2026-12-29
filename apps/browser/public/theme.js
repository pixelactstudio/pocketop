// Sets the theme that was chosen in this browser before anything is drawn, so that nothing flashes.
// A script of its own, because the content security policy allows none inside the page.
// The key and the values are those of `src/prefs.ts`.
function theme() {
  try {
    document.documentElement.dataset.theme = localStorage.getItem('pocketop-theme') ?? 'system';
  } catch {
    // Without storage it follows the system.
  }
}
theme();
// Chosen in another tab.
addEventListener('storage', theme);
