using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;

namespace CrossDeckHost.Server;

/// <summary>
/// Selects one operational IPv4 LAN interface (plus an optional Tailscale 100.64.0.0/10 interface)
/// and provides the peer-filtering policy used by every CrossDeck listener. There is deliberately no
/// IPAddress.Any fallback.
/// </summary>
public sealed class LanBinding
{
    private LanBinding(IPAddress address, IPAddress mask, IPAddress? tailscaleAddress)
    {
        Address = address;
        Mask = mask;
        TailscaleAddress = tailscaleAddress;
    }

    public IPAddress Address { get; }
    public IPAddress Mask { get; }
    public IPAddress? TailscaleAddress { get; }

    public static bool IsTailscaleAddress(IPAddress address)
    {
        if (address.AddressFamily != AddressFamily.InterNetwork)
            return false;

        var bytes = address.GetAddressBytes();
        return bytes[0] == 100 && (bytes[1] & 0xC0) == 64;
    }

    public static LanBinding Detect()
    {
        var candidates = new List<(IPAddress Address, IPAddress Mask, bool HasGateway)>();
        var tailscaleCandidates = new List<(IPAddress Address, bool IsNamedTailscale)>();

        foreach (var networkInterface in NetworkInterface.GetAllNetworkInterfaces())
        {
            if (networkInterface.OperationalStatus != OperationalStatus.Up ||
                networkInterface.NetworkInterfaceType == NetworkInterfaceType.Loopback)
                continue;

            IPInterfaceProperties properties;
            try
            {
                properties = networkInterface.GetIPProperties();
            }
            catch
            {
                continue;
            }

            var isNamedTailscale =
                networkInterface.Name.Contains("Tailscale", StringComparison.OrdinalIgnoreCase) ||
                networkInterface.Description.Contains("Tailscale", StringComparison.OrdinalIgnoreCase);

            var hasGateway = properties.GatewayAddresses.Any(gateway =>
                gateway.Address.AddressFamily == AddressFamily.InterNetwork);

            foreach (var unicast in properties.UnicastAddresses)
            {
                if (unicast.Address.AddressFamily != AddressFamily.InterNetwork ||
                    unicast.IPv4Mask is null ||
                    IPAddress.IsLoopback(unicast.Address) ||
                    unicast.Address.Equals(IPAddress.Any) ||
                    unicast.Address.GetAddressBytes()[0] == 169)
                    continue;

                if (IsTailscaleAddress(unicast.Address))
                {
                    tailscaleCandidates.Add((unicast.Address, isNamedTailscale));
                    continue;
                }

                if (networkInterface.NetworkInterfaceType == NetworkInterfaceType.Tunnel)
                    continue;

                candidates.Add((unicast.Address, unicast.IPv4Mask, hasGateway));
            }
        }

        var selected = candidates
            .OrderByDescending(candidate => candidate.HasGateway)
            .FirstOrDefault();

        var selectedTailscale = tailscaleCandidates
            .OrderByDescending(candidate => candidate.IsNamedTailscale)
            .FirstOrDefault();

        return selected.Address is null
            ? new LanBinding(IPAddress.Loopback, IPAddress.Parse("255.0.0.0"), selectedTailscale.Address)
            : new LanBinding(selected.Address, selected.Mask, selectedTailscale.Address);
    }

    public bool IsAllowedPeer(IPAddress peer)
    {
        if (TailscaleAddress is not null && IsTailscaleAddress(peer))
            return true;

        if (Address.Equals(IPAddress.Loopback))
            return IPAddress.IsLoopback(peer);

        if (peer.AddressFamily != AddressFamily.InterNetwork)
            return false;

        var localBytes = Address.GetAddressBytes();
        var peerBytes = peer.GetAddressBytes();
        var maskBytes = Mask.GetAddressBytes();
        for (var i = 0; i < localBytes.Length; i++)
        {
            if ((localBytes[i] & maskBytes[i]) != (peerBytes[i] & maskBytes[i]))
                return false;
        }

        return true;
    }
}
