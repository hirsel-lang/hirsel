_Static_assert(sizeof(struct hs_net_datagram) == 40 && sizeof(struct hs_net_received) == 88,
               "unexpected UDP layout");

enum { NET_UDP_SEGMENT = 103, NET_UDP_GRO = 104 };

int64_t hs_net_udp_setup(int fd, uint8_t v6, uint8_t coalesce) {
    if (v6 > 1 || coalesce > 1) return -EINVAL;
    int level = v6 ? IPPROTO_IPV6 : IPPROTO_IP;
    int on = 1;
    int opt = v6 ? IPV6_RECVTCLASS : IP_RECVTOS;
    if (setsockopt(fd, level, opt, &on, sizeof on)) return -errno;
#ifdef __APPLE__
    opt = v6 ? IPV6_DONTFRAG : IP_DONTFRAG;
#else
    if (coalesce && setsockopt(fd, IPPROTO_UDP, NET_UDP_GRO, &on, sizeof on)) return -errno;
    opt = v6 ? IPV6_MTU_DISCOVER : IP_MTU_DISCOVER;
    on = v6 ? IPV6_PMTUDISC_PROBE : IP_PMTUDISC_PROBE;
#endif
    return result(setsockopt(fd, level, opt, &on, sizeof on));
}

enum { RECEIVE_WINDOW = 16 };
#ifndef HIRSEL_NET_SEND_MESSAGES
#define HIRSEL_NET_SEND_MESSAGES 32
#endif
#ifndef HIRSEL_NET_IOVECS
#define HIRSEL_NET_IOVECS 64
#endif

#ifdef __APPLE__
struct message { struct msghdr msg_hdr; uint32_t msg_len; };
typedef struct message message;
#define RECEIVED_TOS IP_RECVTOS
#else
typedef struct mmsghdr message;
#define RECEIVED_TOS IP_TOS
#endif

_Static_assert(HIRSEL_NET_SEND_MESSAGES > 0 && HIRSEL_NET_SEND_MESSAGES <= 1024 &&
                   HIRSEL_NET_IOVECS > 0 && HIRSEL_NET_IOVECS <= 1024 &&
                   HIRSEL_NET_SEND_MESSAGES * (sizeof(message) + sizeof(struct sockaddr_storage) +
                                                64 + sizeof(size_t)) +
                           HIRSEL_NET_IOVECS * sizeof(struct iovec) <= 16384,
               "invalid UDP send scratch budget");

int64_t hs_net_udp_send(int fd, const void *data, uint64_t len, const struct hs_net_datagram *packets,
                        uint32_t count) {
    if (!count || count > HIRSEL_NET_IOVECS || len > SSIZE_MAX) return -EINVAL;
    union endpoint peers[HIRSEL_NET_SEND_MESSAGES];
    struct iovec spans[HIRSEL_NET_IOVECS];
    message messages[HIRSEL_NET_SEND_MESSAGES] = {0};
    uint32_t ends[HIRSEL_NET_SEND_MESSAGES];
    _Alignas(struct cmsghdr) unsigned char control[HIRSEL_NET_SEND_MESSAGES][64] = {0};
    uint32_t used = 0;
    for (uint32_t at = 0; at < count;) {
        if (used == HIRSEL_NET_SEND_MESSAGES) return -EINVAL;
        uint32_t i = used++;
        const struct hs_net_datagram *p = &packets[at];
        uint32_t width = p->segments;
        if (!width || width > count - at || width > 64) return -EINVAL;
        uint64_t total = 0;
        for (uint32_t j = at; j < at + width; ++j) {
            const struct hs_net_datagram *part = &packets[j];
            if (part->at > len || part->len > len - part->at) return -EINVAL;
            if (width > 1 && (!part->len || part->len > p->len ||
                (part->len != p->len && j + 1 != at + width) ||
                part->traffic != p->traffic || memcmp(&part->peer, &p->peer, sizeof p->peer)))
                return -EINVAL;
            total += part->len;
            spans[j] = (struct iovec){part->len ? (char *)data + part->at : NULL, part->len};
        }
        if (width > 1 && total > 65507) return -EINVAL;
        int v6 = p->peer.family;
        struct msghdr *m = &messages[i].msg_hdr;
        if (v6 == 1) {
            peers[i].v6 = address6(p->peer.hi, p->peer.lo, p->peer.port);
            m->msg_namelen = sizeof peers[i].v6;
        } else if (!v6 && !p->peer.hi && p->peer.lo <= UINT32_MAX) {
            peers[i].v4 = address4(p->peer.lo, p->peer.port);
            m->msg_namelen = sizeof peers[i].v4;
        } else {
            return -EINVAL;
        }
        m->msg_name = &peers[i];
        m->msg_iov = &spans[at];
        m->msg_iovlen = width;
        m->msg_control = control[i];
        m->msg_controllen = CMSG_SPACE(sizeof(int));
        struct cmsghdr *c = CMSG_FIRSTHDR(m);
        c->cmsg_level = v6 ? IPPROTO_IPV6 : IPPROTO_IP;
        c->cmsg_type = v6 ? IPV6_TCLASS : IP_TOS;
        int traffic = p->traffic;
        c->cmsg_len = CMSG_LEN(sizeof traffic);
        memcpy(CMSG_DATA(c), &traffic, sizeof traffic);
        if (width > 1) {
#ifdef __APPLE__
            return -EINVAL;
#else
            uint16_t stride = p->len;
            m->msg_controllen += CMSG_SPACE(sizeof stride);
            c = CMSG_NXTHDR(m, c);
            c->cmsg_level = IPPROTO_UDP;
            c->cmsg_type = NET_UDP_SEGMENT;
            c->cmsg_len = CMSG_LEN(sizeof stride);
            memcpy(CMSG_DATA(c), &stride, sizeof stride);
#endif
        }
        at += width;
        ends[i] = at;
    }
#ifdef __APPLE__
    for (uint32_t i = 0; i < used; ++i) {
        if (sendmsg(fd, &messages[i].msg_hdr, MSG_DONTWAIT) < 0) return i ? (int)ends[i - 1] : -errno;
    }
    return count;
#else
    int sent = sendmmsg(fd, messages, used, MSG_DONTWAIT | MSG_NOSIGNAL);
    if (sent < 0) return -errno;
    return sent ? ends[sent - 1] : 0;
#endif
}

static int receive_window(int fd, message *messages, uint32_t count) {
#ifdef __APPLE__
    for (uint32_t i = 0; i < count; ++i) {
        struct msghdr *m = &messages[i].msg_hdr;
        int whole = 0;
        socklen_t len = sizeof whole;
        if (m->msg_iov->iov_len < 65535) {
            if (recv(fd, NULL, 0, MSG_PEEK | MSG_DONTWAIT) < 0 ||
                getsockopt(fd, SOL_SOCKET, SO_NREAD, &whole, &len)) return i ? (int)i : -errno;
        }
        ssize_t n = recvmsg(fd, m, MSG_DONTWAIT);
        if (n < 0) return i ? (int)i : -errno;
        messages[i].msg_len = (m->msg_flags & MSG_TRUNC) && whole > n ? whole : n;
    }
    return count;
#else
    return result(recvmmsg(fd, messages, count, MSG_DONTWAIT | MSG_TRUNC, NULL));
#endif
}

int64_t hs_net_udp_receive(int fd, void *data, uint64_t room, uint32_t stride,
                           struct hs_net_received *packets, uint32_t count) {
    if (!count || room > SSIZE_MAX) return -EINVAL;
    if (count > RECEIVE_WINDOW) count = RECEIVE_WINDOW;
    if ((uint64_t)stride * count > room) return -EINVAL;
    union endpoint peers[RECEIVE_WINDOW];
    struct iovec spans[RECEIVE_WINDOW];
    message messages[RECEIVE_WINDOW] = {0};
    _Alignas(struct cmsghdr) unsigned char control[RECEIVE_WINDOW][128];
    for (uint32_t i = 0; i < count; ++i) {
        struct msghdr *m = &messages[i].msg_hdr;
        m->msg_name = &peers[i];
        m->msg_namelen = sizeof peers[i];
        spans[i] = (struct iovec){stride ? (char *)data + (uint64_t)i * stride : NULL, stride};
        m->msg_iov = &spans[i];
        m->msg_iovlen = 1;
        m->msg_control = control[i];
        m->msg_controllen = sizeof control[i];
    }
    int received = receive_window(fd, messages, count);
    for (int i = 0; i < received; ++i) {
        struct msghdr *m = &messages[i].msg_hdr;
        struct hs_net_received item = {.stamp.stage = UINT32_MAX};
        int rc = decode(&peers[i], m->msg_namelen, &item.packet.peer);
        item.discarded = rc < 0 || (m->msg_flags & MSG_CTRUNC);
        item.packet.at = (uint64_t)i * stride;
        item.packet.len = messages[i].msg_len;
        for (struct cmsghdr *c = CMSG_FIRSTHDR(m); c; c = CMSG_NXTHDR(m, c)) {
            if (c->cmsg_level == IPPROTO_IP && c->cmsg_type == RECEIVED_TOS &&
                c->cmsg_len >= CMSG_LEN(1)) item.packet.traffic = *CMSG_DATA(c);
            if (c->cmsg_level == IPPROTO_IPV6 && c->cmsg_type == IPV6_TCLASS &&
                c->cmsg_len >= CMSG_LEN(sizeof(int))) {
                int traffic;
                memcpy(&traffic, CMSG_DATA(c), sizeof traffic);
                item.packet.traffic = traffic;
            }
#ifdef __linux__
            if (c->cmsg_level == IPPROTO_UDP && c->cmsg_type == NET_UDP_GRO) {
                int width = 0;
                if (c->cmsg_len == CMSG_LEN(sizeof width)) memcpy(&width, CMSG_DATA(c), sizeof width);
                if (item.stride || width <= 0) item.discarded = 1;
                item.stride = width;
            }
            read_stamp(c, &item.stamp);
#endif
        }
        packets[i] = item;
    }
    return received;
}
