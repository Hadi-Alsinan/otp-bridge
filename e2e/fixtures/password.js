document.getElementById('step1').addEventListener('submit', (event) => {
  event.preventDefault();
  event.target.remove();
  document.getElementById('step2').classList.remove('hidden');
});
