#include "fault_fixture.h"
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

extern void *store_crash_new(uint64_t);
extern void store_crash_damage_seed(void *,uint64_t);
extern uint64_t store_crash_manifest_inode(void *, uint8_t);
extern void store_crash_phase(void *, uint64_t);
extern HirselCoreHostOutcome store_crash_op(void *, uint8_t, uint8_t, uint64_t,
    const uint8_t *, size_t, uint8_t *, size_t, size_t);
extern uint64_t store_crash_events(void *);
extern uint8_t store_crash_acked(void *);
extern uint64_t store_crash_floor(void *);
extern void store_crash_sync_failure(void *, uint8_t);
extern uint64_t store_crash_failed_syncs(void *);
extern void store_crash_free(void *);
extern void store_crash_orphan_end(void *);
extern uint8_t store_crash_crashed(void *);
extern void store_crash_expect_read_only(void *);
extern void store_crash_journal_fork(void *, uint8_t);
extern void store_crash_armed_io(void *, uint64_t *);
extern uint8_t store_crash_intercepted(const void *);
extern uint8_t store_crash_load_snapshot(void *, const char *, size_t);

_Static_assert(sizeof(HirselCoreHostOutcome)==32, "provider outcome ABI");

static HirselCoreWait ready(void *state,HirselCoreHostRequest *request,uint64_t token) {
    (void)state;
    (void)token;
    if(request->operation==15 || request->operation==77) return (HirselCoreWait){1,UINT64_MAX};
    return (HirselCoreWait){0};
}
static uint64_t scratch_dirs;
static HirselCoreStep issue(void *state,HirselCoreHostRequest *r,uint64_t token) {
    (void)token;
    if(r->operation==15 || r->operation==77) return (HirselCoreStep){0};
    const uint64_t scratch_handle=UINT64_C(1)<<48;
    if(r->operation==7) {
        char name[32];
        int count=snprintf(name,sizeof name,"scratch-%llu",(unsigned long long)++scratch_dirs);
        if(count<0 || (size_t)count>r->buffer.capacity-r->buffer.len) abort();
        memcpy(r->buffer.data+r->buffer.len,name,(size_t)count);
        r->buffer.len+=(size_t)count;
        return (HirselCoreStep){.outcome.value=scratch_handle+scratch_dirs};
    }
    uint8_t path[4096];
    const uint8_t *used_path=r->path;
    size_t path_len=r->path_len;
    if(r->handle>=scratch_handle && (r->operation==0 || r->operation==8 || r->operation==14 ||
                                    r->operation==44 || r->operation==46)) {
        char prefix[32];
        size_t n=(size_t)snprintf(prefix,sizeof prefix,"scratch-%llu/",(unsigned long long)(r->handle-scratch_handle));
        size_t prefixes=r->operation==14 ? 2 : 1;
        if(n>=sizeof prefix || r->path_len>sizeof path-prefixes*n) abort();
        memcpy(path,prefix,n);
        memcpy(path+n,r->path,r->path_len);
        if(r->operation==14) {
            const uint8_t *sep=memchr(r->path,0,r->path_len);
            if(!sep) abort();
            size_t second=(size_t)(sep-r->path)+1;
            memcpy(path+n+second,prefix,n);
            memcpy(path+2*n+second,r->path+second,r->path_len-second);
        }
        used_path=path;
        path_len+=prefixes*n;
    }
    HirselCoreHostOutcome out=store_crash_op(state,r->operation,r->mode,r->handle,
        used_path,path_len,r->buffer.data,r->buffer.len,r->buffer.capacity);
    if(!out.error.tag) {
        if(r->operation==1 || r->operation==37) r->buffer.len+=(size_t)out.value;
        if(r->operation==18 || r->operation==45) r->buffer.len+=(size_t)out.written;
        if(r->operation==46 || r->operation==47) r->buffer.len+=8;
    }
    return (HirselCoreStep){.outcome=out};
}
static HirselCoreStep resume(void *state,HirselCoreHostRequest *r,uint64_t token) {
    (void)state; (void)r; (void)token; abort();
}
static HirselCoreHostOutcome cancel(void *state,HirselCoreHostRequest *r,uint64_t token,uint8_t why) {
    (void)state; (void)r; (void)token; (void)why; abort();
}
static HirselCoreHostOutcome deliver(void *state,HirselCoreHostRequest *r,HirselCoreHostOutcome out) {
    (void)state; (void)r; return out;
}
static void diagnostic(void *state,const uint8_t *data,size_t len) {
    (void)state; if(write(2,data,len)!=(ssize_t)len) abort();
}
static uint8_t run_crash_once(const HirselCoreOsConfig *input,HirselCoreEntry entry,int units,
    const char *scenario,const char *raw_cut) {
    uint64_t cut=!strcmp(raw_cut,"count")?UINT64_MAX:strtoull(raw_cut,0,10);
    int false_ack=!strcmp(raw_cut,"false-ack");
    if(false_ack && (strcmp(scenario,"genesis") || input->args_len!=2)) return 120;
    if(false_ack) cut=0;
    if(input->args_len==3 || (input->args_len==4 &&
        (input->args[2].len!=1 || input->args[2].data[0]!='0'))) return 120;
    scratch_dirs=0;
    int uncut=!strcmp(raw_cut,"count");
    enum { ORPHAN_END_SYNC_FAILURE=6, SECOND_SEGMENT_SHORT_WRITE=9 };
    int recovery_failure=!strcmp(scenario,"orphan-end-recovery-sync");
    uint8_t failure=(!strcmp(scenario,"poison-segment") || !strcmp(scenario,"poison-cut"))?1:
        !strcmp(scenario,"poison-end")?2:!strcmp(scenario,"poison-pack")?3:
        !strcmp(scenario,"poison-write")?4:!strcmp(scenario,"journal-place-split")?5:
        !strcmp(scenario,"journal-place-short")?SECOND_SEGMENT_SHORT_WRITE:
        recovery_failure?ORPHAN_END_SYNC_FAILURE:0;
    int orphan_end=recovery_failure || !strcmp(scenario,"orphan-end");
    if((failure && failure!=5) || orphan_end) cut=UINT64_MAX;
    uint64_t damage_seed=0;
    if(input->args_len==4) {
        char raw_damage[32]={0};
        size_t len=input->args[3].len;
        if(cut==UINT64_MAX || len==0 || len>=sizeof raw_damage) return 120;
        if(input->args[1].len==0 || strspn(raw_cut,"0123456789")!=input->args[1].len) return 120;
        memcpy(raw_damage,input->args[3].data,len);
        if(strspn(raw_damage,"0123456789")!=len) return 120;
        errno=0;
        damage_seed=strtoull(raw_damage,0,10);
        if(errno==ERANGE) return 120;
    }
    int numeric=cut!=UINT64_MAX;
    void *state=store_crash_new(cut);
    if(input->args_len==4) store_crash_damage_seed(state,damage_seed);
    store_crash_sync_failure(state,failure);
    if(orphan_end) store_crash_orphan_end(state);
    int fork_image=!strcmp(scenario,"journal-fork")?0:!strcmp(scenario,"journal-fork-ack-cut")?1:
        !strcmp(scenario,"journal-fork-complete")?2:!strcmp(scenario,"journal-fork-torn")?3:
        !strcmp(scenario,"journal-fork-bad-end")?4:-1;
    if(fork_image>=0) {
        store_crash_journal_fork(state,(uint8_t)fork_image);
    }
    HirselCoreProvider provider={state,ready,issue,resume,cancel,deliver};
    HirselCoreEntryGrant caps[16]; uint64_t grants[16];
    for(size_t i=0;i<input->parameters_len;i++) {
        uint8_t kind=input->parameters[i].kind;
        caps[i]=(HirselCoreEntryGrant){kind,&provider,kind==0?7:0,false}; grants[i]=i+1;
    }
    static const char *phases[]={"init","write","read","reopen"};
    static const uint64_t reopen_order[]={0,1,3,2};
    const char *load_dir=getenv("HIRSEL_W2_LOAD_DIR");
    int load_only=load_dir && *load_dir;
    if(load_only && !store_crash_load_snapshot(state,load_dir,strlen(load_dir))) {
        fprintf(stderr,"W2 load snapshot failed: %s\n",load_dir);
        store_crash_free(state);
        return 120;
    }
    int reopen=orphan_end;
    int read_only=!strcmp(scenario,"read-only");
    int publication=!strcmp(scenario,"publication-retain");
    uint64_t original_manifest[2]={0};
    uint8_t status=0;
    uint64_t total_runs=load_only?1:(reopen && !recovery_failure?4:3);
    for(uint64_t run=0;run<total_runs;run++) {
        uint64_t phase=load_only?2:(reopen?reopen_order[run]:run);
        store_crash_phase(state,phase);
        if(phase==2 && read_only) store_crash_expect_read_only(state);
        if(phase==1 && (read_only || publication)) {
            for(uint8_t slot=0;slot<2;slot++) original_manifest[slot]=store_crash_manifest_inode(state,slot);
        }
        unsigned replaced=0;
        if(phase==2 && (read_only || publication)) {
            for(uint8_t slot=0;slot<2;slot++)
                replaced+=store_crash_manifest_inode(state,slot)!=original_manifest[slot];
        }
        const char *expected=store_crash_acked(state)||(read_only && replaced==2)?"new":"prefix";
        if(phase==2 && publication) {
            int committed=replaced!=0;
            if(store_crash_acked(state) && !committed) {
                fprintf(stderr,"publication acknowledged before its MANIFEST was durable\n");status=120;break;
            }
            expected=committed?"new":"old";
        }
        if(false_ack && phase==2) {
            if(!store_crash_intercepted(state) || store_crash_acked(state)) {status=120;break;}
            fprintf(stderr,"W2 false ack: no durable creation, requiring new\n");
            expected="new";
        }
        char floor[32];
        snprintf(floor,sizeof floor,"%llu",(unsigned long long)store_crash_floor(state));
        HirselCoreBuffer args[4]={
            {(uint8_t*)phases[phase],strlen(phases[phase]),0},
            {(uint8_t*)scenario,strlen(scenario),0},
            {(uint8_t*)expected,strlen(expected),0},
            {(uint8_t*)floor,strlen(floor),0}
        };
        HirselCoreProcessConfig cfg={0};
        cfg.root_limit=input->root_limit; cfg.args=args; cfg.args_len=4;
        cfg.grants=grants; cfg.grants_len=input->parameters_len;
        cfg.provider=&provider; cfg.state=state; cfg.diagnostic=diagnostic;
        cfg.stop_fd=2; cfg.capabilities=caps; cfg.capabilities_len=input->parameters_len;
        if(units) {
            /* The W2 provider is shared and serial. All simulated units run on one worker. */
            HirselCoreOsConfig serial=*input;
            serial.workers=1;
            status=hirsel_core_os_run_config_with_units(&serial,&cfg,entry,NULL);
        } else status=hirsel_core_run(&cfg,entry);
        if(status) {fprintf(stderr,"store phase %s: status %u\n",phases[phase],status);break;}
        if(phase==1 && failure && !recovery_failure && (failure!=5 || uncut) && store_crash_failed_syncs(state)!=1) {
            fprintf(stderr,"named sync failure was not reached\n");status=120;break;
        }
        if(phase==1 && (failure==5 || failure==SECOND_SEGMENT_SHORT_WRITE) && store_crash_failed_syncs(state) &&
            (store_crash_floor(state)!=2 || !store_crash_acked(state))) {
            fprintf(stderr,"byte split did not settle A as durable and B as failed\n");status=120;break;
        }
        if(recovery_failure && phase==3 && store_crash_failed_syncs(state)!=1) {
            fprintf(stderr,"recovery directory sync failure was not reached once\n");status=120;break;
        }
        if(orphan_end && (phase==1 || (phase==3 && !recovery_failure)) && !store_crash_crashed(state)) {
            fprintf(stderr,"orphan END crash was not reached in phase %s\n",phases[phase]);status=120;break;
        }
        if(phase==1 && !strcmp(scenario,"journal-sync-count")) {
            uint64_t io[4]; store_crash_armed_io(state,io);
            if(io[0]!=0 || io[1]!=1 || io[2]!=1 || io[3]!=0) {
                fprintf(stderr,"sync count: %llu END opens, %llu END syncs, %llu segment syncs, %llu other syncs; want 0 1 1 0\n",
                    (unsigned long long)io[0],(unsigned long long)io[1],(unsigned long long)io[2],(unsigned long long)io[3]);
                status=120;break;
            }
        }
        if(phase==1 && numeric && !store_crash_intercepted(state) &&
            (store_crash_crashed(state) || store_crash_events(state)!=cut || !store_crash_acked(state))) {
            fprintf(stderr,"W2 cut %llu was not reached: %llu steps, %s\n",(unsigned long long)cut,
                (unsigned long long)store_crash_events(state),store_crash_acked(state)?"completed":"not completed");
            status=120;break;
        }
        if(phase==1 && uncut && !reopen && !store_crash_acked(state)) {
            fprintf(stderr,"uncut store run did not acknowledge its checkpoint\n");status=120;break;
        }
    }
    if(!status) printf("cuts %llu\n",(unsigned long long)store_crash_events(state));
    store_crash_free(state);
    return status;
}

static uint8_t run_crash(const HirselCoreOsConfig *input,HirselCoreEntry entry,int units) {
    if(input->args_len<2 || input->args_len>4 || input->parameters_len>16) return 120;
    char scenario[64]={0};
    if(input->args[0].len>=sizeof scenario) return 120;
    memcpy(scenario,input->args[0].data,input->args[0].len);
    char raw_cut[128]={0};
    if(input->args[1].len>=sizeof raw_cut) return 120;
    memcpy(raw_cut,input->args[1].data,input->args[1].len);
    return run_crash_once(input,entry,units,scenario,raw_cut);
}

uint8_t hirsel_fault_law_fixture_start(const HirselCoreOsConfig *input,
    const HirselCoreView *names,const HirselCoreSourceTable *sources,HirselCoreEntry entry,bool units, HirselFaultRun next, void *next_state) {
    (void)next;
    (void)next_state;
    (void)names;
    (void)sources;
    return run_crash(input,entry,units);
}
