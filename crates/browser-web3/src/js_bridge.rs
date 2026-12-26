/// Lightweight isolated JS proxy injected at document creation (AddScriptToExecuteOnDocumentCreated).
/// Implements EIP-1193 (window.ethereum) and EIP-6963 (eip6963:announceProvider).
/// Contains NO private keys or signing logic; all sensitive calls go through window.chrome.webview.postMessage.
pub const EIP1193_EIP6963_INJECT_JS: &str = r#"(function() {
  if (window.__sparrowWeb3Injected) return;
  window.__sparrowWeb3Injected = true;

  const pending = new Map();
  const listeners = new Map();
  let reqId = 1;
  let currentChainId = '0x1';
  let currentAccounts = [];

  function emit(event, payload) {
    const set = listeners.get(event);
    if (!set) return;
    for (const fn of set) {
      try { fn(payload); } catch (_) {}
    }
  }

  window.__sparrowWeb3Resolve = function(id, result, error) {
    const entry = pending.get(id);
    if (!entry) return;
    pending.delete(id);
    if (error) {
      const err = new Error(error.message || 'Sparrow Web3 Error');
      err.code = error.code || 4001;
      entry.reject(err);
    } else {
      if (entry.method === 'eth_requestAccounts' || entry.method === 'eth_accounts') {
        if (Array.isArray(result)) {
          currentAccounts = result;
          emit('accountsChanged', currentAccounts);
        }
      } else if (entry.method === 'eth_chainId') {
        if (typeof result === 'string') {
          currentChainId = result;
        }
      } else if (entry.method === 'wallet_switchEthereumChain' && entry.params && entry.params[0]) {
        currentChainId = entry.params[0].chainId || currentChainId;
        emit('chainChanged', currentChainId);
      }
      entry.resolve(result);
    }
  };

  const provider = {
    isSparrow: true,
    isMetaMask: false,
    get chainId() { return currentChainId; },
    get selectedAddress() { return currentAccounts[0] || null; },
    isConnected: function() { return true; },
    request: function(args) {
      if (!args || typeof args.method !== 'string') {
        return Promise.reject(new Error('Invalid JSON-RPC request'));
      }
      const id = reqId++;
      return new Promise(function(resolve, reject) {
        pending.set(id, { resolve, reject, method: args.method, params: args.params });
        const payload = JSON.stringify({
          type: 'sparrow_web3_rpc',
          id: id,
          method: args.method,
          params: args.params || [],
          origin: window.location.origin
        });
        if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {
          window.chrome.webview.postMessage(payload);
        } else {
          pending.delete(id);
          reject(new Error('Sparrow Web3 IPC bridge unavailable'));
        }
      });
    },
    on: function(event, fn) {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(fn);
    },
    removeListener: function(event, fn) {
      const set = listeners.get(event);
      if (set) set.delete(fn);
    }
  };

  try {
    Object.defineProperty(window, 'ethereum', {
      value: provider,
      writable: false,
      configurable: true
    });
  } catch (_) {
    window.ethereum = provider;
  }

  const info = Object.freeze({
    uuid: '5e8c2f3e-8d4a-4b11-9c2d-77a9e4e2a001',
    name: 'Sparrow Wallet',
    icon: 'data:image/svg+xml;utf8,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="%231a73e8"/><path d="M18 36l14-18 14 18-14 10z" fill="%23fff"/></svg>',
    rdns: 'app.sparrowbrowser.wallet'
  });

  function announce() {
    window.dispatchEvent(new CustomEvent('eip6963:announceProvider', {
      detail: Object.freeze({ info: info, provider: provider })
    }));
  }

  window.addEventListener('eip6963:requestProvider', announce);
  announce();
})();"#;
