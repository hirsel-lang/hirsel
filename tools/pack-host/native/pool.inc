enum { CLASS_BYTES = 8 << 20, MAX_GROUPS = 32, MAX_PINS = 4096 };

static int reap_call(pid_t child) {
    int status;
    long waited;
    do waited = pack_os(wait4, child, &status, 0, NULL); while (waited < 0 && errno == EINTR);
    if (waited != child) return EIO;
    if (WIFSIGNALED(status) && WTERMSIG(status) == SIGALRM) return ETIMEDOUT;
    return status ? EIO : 0;
}

static int drop_child(ChildOwner child) {
    uint8_t release = 1;
    long n;
    do n = pack_os(sendto, child.fd, &release, 1, MSG_NOSIGNAL, NULL, 0); while (n < 0 && errno == EINTR);
    pack_os(shutdown, child.fd, SHUT_RDWR);
    close(child.fd);
    int rc = reap_call(child.pid);
    return n == 1 ? rc : EIO;
}

// A child-created Held may own arbitrary child-local pointers. Its drop
// recipe must execute in that address space, with the original task payer.
static int contained_call(Place *place, HirselCoreContext *ctx, bool granted, uint64_t input,
                          uint64_t *answer, PlaceReply *payload, ChildOwner *owner, uint64_t ordinal) {
    int channel[2];
    *payload = (PlaceReply){0};
    *owner = (ChildOwner){0};
#ifdef __APPLE__
    if (pack_os(socketpair, AF_UNIX, SOCK_STREAM, 0, channel)) return errno;
    if (fcntl(channel[0], F_SETFD, FD_CLOEXEC) || fcntl(channel[1], F_SETFD, FD_CLOEXEC)) {
        int error = errno;
        close(channel[0]);
        close(channel[1]);
        return error;
    }
#else
    if (pack_os(socketpair, AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, channel)) return errno;
#endif
    struct { uint64_t answer; int error; PlaceReply payload; bool retained; } reply = {0};
    pid_t parent = process_id();
#ifdef __APPLE__
    pid_t child = fork();
#elif defined(SYS_fork)
    pid_t child = syscall(SYS_fork);
#else
    pid_t child = syscall(SYS_clone, SIGCHLD, 0, NULL, NULL, 0);
#endif
    if (!child) {
        close(channel[0]);
        struct itimerval timer = {.it_value.tv_usec=250000}, stopped = {0};
#ifdef __APPLE__
        sigset_t mask;
        sigemptyset(&mask);
        sigaddset(&mask, SIGALRM);
        if (getppid() != parent || signal(SIGALRM, SIG_DFL) == SIG_ERR ||
            sigprocmask(SIG_UNBLOCK, &mask, NULL) || pack_os(setitimer, ITIMER_REAL, &timer, NULL)) exit_child(1);
#else
        if (syscall(SYS_prctl, PR_SET_PDEATHSIG, SIGKILL) || syscall(SYS_getppid) != parent)
            exit_child(1);
        uint64_t mask = UINT64_C(1) << (SIGALRM - 1);
        struct { uintptr_t handler, flags, restorer; uint64_t mask; } action = {0};
        if (syscall(SYS_rt_sigaction, SIGALRM, &action, NULL, sizeof mask) ||
            syscall(SYS_rt_sigprocmask, SIG_UNBLOCK, &mask, NULL, sizeof mask) ||
            pack_os(setitimer, ITIMER_REAL, &timer, NULL)) exit_child(1);
#endif
        reply.error = hpr_place_call(place, ctx, granted, input, &reply.answer, ordinal);
        reply.payload = hpr_place_recorded();
        void *held = reply.payload.held;
        if (held && hpr_place_child_held(held)) {
            if (pack_os(setitimer, ITIMER_REAL, &stopped, NULL)) exit_child(1);
            reply.payload.held = NULL;
            reply.retained = true;
        }
        if (write(channel[1], &reply, sizeof reply) != sizeof reply) exit_child(1);
        if (reply.retained) {
            uint8_t release = 0;
            long got;
            do got = read(channel[1], &release, 1); while (got < 0 && errno == EINTR);
            if (got != 1 || release != 1 || pack_os(setitimer, ITIMER_REAL, &timer, NULL) ||
                hpr_place_held_drop(ctx, held)) exit_child(1);
        }
        exit_child(0);
        __builtin_unreachable();
    }
    int error = errno;
    close(channel[1]);
    if (child > 0) {
        // A concurrent fork may inherit a writer. Observe child exit even
        // when that writer is still open in a retained address space.
#ifdef __APPLE__
        int event = kqueue();
        if (event >= 0) {
            struct kevent ev;
            EV_SET(&ev, child, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
            if (kevent(event, &ev, 1, NULL, 0, NULL) < 0) { close(event); event = -1; }
        }
#else
        int event = syscall(SYS_pidfd_open, child, 0);
#endif
        struct pollfd ready[] = {{channel[0], POLLIN, 0}, {event, POLLIN, 0}};
        int rc;
        do rc = poll(ready, 2, event < 0 ? 1000 : -1); while (rc < 0 && errno == EINTR);
        if (event >= 0) close(event);
        long got;
        do got = pack_os(recvfrom, channel[0], &reply, sizeof reply, MSG_DONTWAIT | MSG_WAITALL, NULL, NULL); while (got < 0 && errno == EINTR);
        if (got != sizeof reply) pack_os(shutdown, channel[0], SHUT_RDWR);
        error = 0;
        if (got == sizeof reply && reply.retained) {
            *owner = (ChildOwner){child, channel[0]};
        } else {
            error = reap_call(child);
            if (!error && got != sizeof reply) error = EIO;
        }
        if (!error) {
            error = reply.error;
            *payload = reply.payload;
            if (!error) *answer = reply.answer;
        }
    }
    if (!owner->pid) close(channel[0]);
    return error;
}

static Run *scheduled(Group *g) {
    Run **at = &pool.runs;
    while (*at) {
        Run *r = *at;
        if (r->root->group == g && !r->finished && (!r->ready || r->first || (r->stopping && !r->incoming))) {
            *at = r->next;
            while (*at) at = &(*at)->next;
            *at = r;
            r->next = NULL;
            return r;
        }
        at = &r->next;
    }
    return NULL;
}

static int deliver(Image *, Request *, PlaceReply, ChildOwner);

static void complete(Run *r, int error) {
    while (r->pins) if (drop_pin(&r->pins)) error = EIO;
    r->status = r->force ? 256 : error ? 1 : 0;
    r->finished = r->stopping = true;
    r->ended(r->cell, r->status);
}

static _Thread_local Group *current_group;

static void finalize_one(Group *g) {
    Escape *job = g->finalize;
    Image *i = job->image;
    pthread_mutex_unlock(&lock);
    int error = job->handle ? hpr_place_finalize(i->place, g->ctx, job->handle)
                            : hpr_place_finish(i->place, g->ctx);
    pthread_mutex_lock(&lock);
    job->error = error;
    job->done = true;
    g->finalize = NULL;
    pthread_cond_broadcast(&changed);
}

// Two pools can be draining each other's deliveries at the same time.
static void await_finalizer(void) {
    if (current_group && current_group->finalize) finalize_one(current_group);
    else pthread_cond_wait(&changed, &lock);
}

static uint8_t serve_group(HirselCoreContext *ctx, const HirselCoreProcessConfig *config,
                           HirselCoreMainResult *result) {
    Group *g = config->state;
    *result = (HirselCoreMainResult){0};
    pthread_mutex_lock(&lock);
    current_group = g;
    g->ctx = ctx;
    g->tid = thread_id();
    while (!g->closing) {
        if (g->finalize) { finalize_one(g); continue; }
        Run *r = scheduled(g);
        if (!r) { pthread_cond_wait(&changed, &lock); continue; }
        Image *i = r->root;
        if (!r->ready) {
            pthread_mutex_unlock(&lock);
            int error = hpr_place_start(i->place, ctx, config);
            if (error) hpr_place_finish(i->place, ctx);
            pthread_mutex_lock(&lock);
            if (error) complete(r, error);
            else r->ready = true;
        } else if (r->first) {
            Request *q = r->first;
            r->first = q->next;
            if (!r->first) r->last = NULL;
            pthread_mutex_unlock(&lock);
            PlaceReply payload;
            ChildOwner child;
            q->error = contained_call(i->place, ctx, q->granted, q->input, &q->answer, &payload, &child, q->ordinal);
            pthread_mutex_lock(&lock);
            q->pin->cause = q->error ? payload.message : (HirselCoreStringMessage){0};
            if (q->receiver) {
                if (!q->error || payload.message.data) {
                    int error = deliver(i, q, payload, child);
                    if (!error) child.pid = 0;
                    if (error) { q->error = error; q->answer = 0; }
                }
                q->receiver->busy = false;
                q->destination->incoming--;
            }
            if (child.pid) {
                pthread_mutex_unlock(&lock);
                if (drop_child(child)) q->error = EIO;
                pthread_mutex_lock(&lock);
            }
            q->pin->busy = false;
            q->done = true;
        } else {
            int error = 0;
            // Release borrowed replies before draining the receiver's own table.
            while (r->pins) if (drop_pin(&r->pins)) error = EIO;
            i->retired = true;
            if (!i->resources) {
                pthread_mutex_unlock(&lock);
                if (hpr_place_finish(i->place, ctx)) error = EIO;
                pthread_mutex_lock(&lock);
            }
            complete(r, error);
        }
        pthread_cond_broadcast(&changed);
    }
    current_group = NULL;
    pthread_mutex_unlock(&lock);
    return 0;
}

static void *group_worker(void *arg) {
    Group *g = arg;
    HirselCoreProcessConfig config = {.root_limit=CLASS_BYTES + INITIAL, .state=g};
    hirsel_core_run(&config, serve_group);
    pthread_mutex_lock(&lock);
    g->stopped = true;
    pthread_cond_broadcast(&changed);
    pthread_mutex_unlock(&lock);
    return NULL;
}

static bool admit_place(Run *r) {
    Image *i = r->root;
    Group *g = pool.groups;
    unsigned count = 0;
    while (g && g->scope != i->plan.scope) { count++; g = g->next; }
    if (!g) {
        if (count >= MAX_GROUPS || !(g = calloc(1, sizeof *g))) return false;
        g->scope = i->plan.scope;
        if (pthread_create(&g->thread, NULL, group_worker, g)) { free(g); return false; }
        g->next = pool.groups;
        pool.groups = g;
    }
    uint64_t charge = hpr_place_allowance(i->place);
    if (g->stopped || charge > CLASS_BYTES - g->used) return false;
    g->used += charge;
    g->users++;
    i->group = g;
    r->started = true;
    pthread_cond_broadcast(&changed);
    while (!r->ready && !r->finished && !g->stopped) pthread_cond_wait(&changed, &lock);
    return r->ready;
}

static void leave_group(Image *i) {
    Group *g = i->group;
    i->group = NULL;
    g->used -= hpr_place_allowance(i->place);
    if (--g->users) return;
    Group **at = &pool.groups;
    while (*at != g) at = &(*at)->next;
    *at = g->next;
    g->closing = true;
    pthread_cond_broadcast(&changed);
    pthread_mutex_unlock(&lock);
    pthread_join(g->thread, NULL);
    free(g);
    pthread_mutex_lock(&lock);
}

int32_t hpr_pool_usage(uint64_t owner, uint64_t *out, uint64_t n) {
    if (n != 3) return EINVAL;
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    Group *g = r && r->ready && !r->stopping ? r->root->group : NULL;
    if (g) { out[0] = g->tid; out[1] = g->users; out[2] = g->used; }
    pthread_mutex_unlock(&lock);
    return g ? 0 : EACCES;
}

static int deliver(Image *i, Request *q, PlaceReply payload, ChildOwner child) {
    const uint8_t *bytes = payload.message.data;
    size_t length = payload.message.len;
    if (payload.message.capacity || !hpr_place_view(i->place, &bytes, &length)) return EACCES;
    if (i->pins >= MAX_PINS || (!i->pins && i->code.size > pool.limit - pool.retired)) return ENOSPC;
    Escape *e = calloc(1, sizeof *e);
    if (!e) return ENOMEM;
    uint64_t band = hirsel_core_pool_pin_data(bytes, length);
    if (band != i->band || (payload.held && !hpr_place_detach(i->place, payload.held))) {
        if (band) hirsel_core_pool_unpin(band);
        free(e);
        return EACCES;
    }
    *e = (Escape){.image=i, .bytes=bytes, .length=length, .handle=payload.held, .child=child};
    if (!i->pins++) pool.retired += i->code.size;
    i->handles += payload.held != NULL || child.pid != 0;
    q->receiver->delivery = e;
    return 0;
}

static int retain(uint64_t owner, uint64_t origin, uint64_t pin, uint64_t recipient,
                  int kind, void *handle, const uint8_t *bytes, size_t length, uint64_t *out) {
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    Pin *p = r ? r->pins : NULL;
    while (p && p->id != pin) p = p->next;
    int error = EACCES;
    if (p && !r->stopping && !p->busy && r->root->place && p->record == &r->root->code &&
        r->root->registration == origin && recipient) {
        Image *i = r->root;
        bool resource = kind == 1;
        if (kind == 2) {
            bytes = p->cause.data;
            length = p->cause.len;
            if (!bytes) { pthread_mutex_unlock(&lock); return ENODATA; }
        }
        if (resource || handle || hpr_place_view(i->place, &bytes, &length)) {
            error = ENOSPC;
            if (i->pins < MAX_PINS && (i->pins || i->code.size <= pool.limit - pool.retired)) {
                Escape *e = calloc(1, sizeof *e);
                error = ENOMEM;
                if (e && (e->id = token())) {
                    if (handle && !hpr_place_detach(i->place, handle)) {
                        free(e);
                        pthread_mutex_unlock(&lock);
                        return EACCES;
                    }
                    e->handle = handle;
                    i->handles += handle != NULL;
                    if (!i->pins++) pool.retired += i->code.size;
                    i->resources += resource;
                    e->image = i;
                    e->recipient = recipient;
                    e->resource = resource;
                    e->bytes = bytes;
                    e->length = length;
                    e->next = pool.escapes;
                    pool.escapes = e;
                    *out = e->id;
                    error = 0;
                } else free(e);
            }
        }
    }
    pthread_mutex_unlock(&lock);
    return error;
}

int32_t hpr_escape(uint64_t owner, uint64_t origin, uint64_t pin, uint64_t recipient,
                   uint8_t kind, uint64_t *out, uint64_t n) {
    if (n != 1 || kind > 2) return EINVAL;
    return retain(owner, origin, pin, recipient, kind, NULL, NULL, 0, out);
}

int hpr_escape_message(uint64_t owner, uint64_t origin, uint64_t pin, uint64_t recipient,
                       HirselCoreStringMessage msg, uint64_t *out) {
    if (!msg.data || msg.capacity) return EINVAL;
    return retain(owner, origin, pin, recipient, false, NULL, msg.data, msg.len, out);
}

static Escape **locate(uint64_t recipient, uint64_t id) {
    Escape **at = &pool.escapes;
    while (*at && ((*at)->id != id || (*at)->recipient != recipient)) at = &(*at)->next;
    return at;
}

int32_t hpr_inspect_escape(uint64_t recipient, uint64_t id, uint8_t *out, uint64_t n) {
    pthread_mutex_lock(&lock);
    Escape *e = *locate(recipient, id);
    int rc = EACCES;
    if (e && !e->resource && !e->handle && n == e->length) {
        memcpy(out, e->bytes, n);
        rc = 0;
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

int32_t hpr_drop_escape(uint64_t recipient, uint64_t id) {
    pthread_mutex_lock(&lock);
    Escape **at = locate(recipient, id);
    Escape *e = *at;
    if (!e) { pthread_mutex_unlock(&lock); return EACCES; }
    *at = e->next;
    int error = release_escape(e);
    pthread_mutex_unlock(&lock);
    return error;
}

static int release_escape(Escape *e) {
    Image *i = e->image;
    int error = 0;
    if (e->child.pid) {
        pthread_mutex_unlock(&lock);
        error = drop_child(e->child);
        pthread_mutex_lock(&lock);
    } else if (e->handle || (e->resource && i->resources == 1 && i->retired)) {
        Group *g = i->group;
        if ((uint64_t)thread_id() == g->tid) {
            pthread_mutex_unlock(&lock);
            error = hpr_place_finalize(i->place, g->ctx, e->handle);
            pthread_mutex_lock(&lock);
        } else {
            while (g->finalize) await_finalizer();
            g->finalize = e;
            pthread_cond_broadcast(&changed);
            while (!e->done) await_finalizer();
            error = e->error;
        }
    }
    if (e->resource) i->resources--;
    if (e->handle || e->child.pid) i->handles--;
    if ((e->resource || e->handle || e->child.pid) && i->detached && !i->resources && !i->handles) leave_group(i);
    if (!e->id) hirsel_core_pool_unpin(i->band);
    if (!--i->pins) {
        pool.retired -= i->code.size;
        if (i->released) reclaim_image(i);
    }
    free(e);
    return error;
}

int hpr_transfer_held(uint64_t owner, uint64_t origin, uint64_t pin, uint64_t recipient,
                      void *handle, uint64_t *out) {
    if (!handle) return EINVAL;
    return retain(owner, origin, pin, recipient, false, handle, NULL, 0, out);
}
