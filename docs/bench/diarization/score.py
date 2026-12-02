import json, sys, itertools
def merge(segs, gap=0.3):
    out=[]
    for x in sorted(segs,key=lambda x:(x["speaker"],x["start"])):
        if out and out[-1]["speaker"]==x["speaker"] and x["start"]-out[-1]["end"]<=gap: out[-1]["end"]=max(out[-1]["end"],x["end"])
        else: out.append(dict(x))
    return out
def frames(segs, key, n, step=0.1):
    out=[set() for _ in range(n)]
    for s in segs:
        for i in range(int(s["start"]/step), min(n,int(s["end"]/step)+1)): out[i].add(s[key])
    return out
def score(truth, pred, dur):
    n=int(dur/0.1)+1
    T=frames(truth,"speaker",n); P=frames(pred,"speaker",n)
    ts=sorted({x for f in T for x in f}); ps=sorted({x for f in P for x in f})
    best=None
    # best one-to-one mapping predicted -> truth speakers (extra predicted speakers map to nothing)
    pad=ps+[None]*max(0,len(ts))
    for perm in set(itertools.permutations(pad, len(ts))):
        m={t:p for t,p in zip(ts,perm)}
        ok=tot=0
        for t,p in zip(T,P):
            if not t: continue
            tot+=1
            ok += 1 if (len(t)==1 and (list(t)[0] in m) and m[list(t)[0]] in p and len(p)==1) else 0
        if best is None or ok>best[0]: best=(ok,tot,m)
    ok,tot,m=best
    # speech detection (is anyone talking), ignoring who
    sp=sum(1 for t,p in zip(T,P) if t and p); miss=sum(1 for t,p in zip(T,P) if t and not p); fa=sum(1 for t,p in zip(T,P) if p and not t)
    return dict(speakers_true=len(ts), speakers_found=len(ps), who_correct_pct=round(100*ok/tot,1), speech_missed_pct=round(100*miss/max(1,sp+miss),1), false_alarm_s=round(fa*0.1,1))
if __name__=="__main__":
    name=sys.argv[1]; r=json.load(open(sys.argv[2])); truth=json.load(open(name+".json"))
    print(name, {k:r[k] for k in ("audio_s","load_s","run_s","realtime_x","peak_rss_mb")}, score(truth,merge(r["segments"]),r["audio_s"]))
