export async function checkDiscoveredHost({ host }) {
  return { nearby: host.startsWith('192.168.') };
}
