export type CollectionEnvironment = 'host' | 'container';
export type SnapshotFreshness = 'fresh' | 'stale' | 'unavailable';
export type MetricStatus = 'available' | 'unavailable' | 'unsupported' | 'not_applicable';

export interface MetricValue<T> {
	value: T | null;
	status: MetricStatus;
	reason: string | null;
}

export interface CollectorConnectivity {
	connected: boolean;
	last_attempt_unix_ms: number | null;
	last_success_unix_ms: number | null;
	last_error: string | null;
}

export interface LoadAverages {
	one: number;
	five: number;
	fifteen: number;
}

export interface CpuMetrics {
	model: string | null;
	logical_cores: MetricValue<number>;
	usage_percent: MetricValue<number>;
	load_averages: MetricValue<LoadAverages>;
}

export interface MemoryUsage {
	total_bytes: number;
	available_bytes: number;
	used_bytes: number;
	used_percent: number;
}

export interface SwapUsage {
	total_bytes: number;
	free_bytes: number;
	used_bytes: number;
	used_percent: MetricValue<number>;
}

export interface DiskUsage {
	total_bytes: number;
	available_bytes: number;
	used_bytes: number;
	used_percent: number;
}

export interface MountMetrics {
	path: string;
	usage: MetricValue<DiskUsage>;
}

export interface SystemSnapshot {
	collected_at_unix_ms: number;
	environment: CollectionEnvironment;
	hostname: string;
	os_name: string;
	os_version: string | null;
	uptime_seconds: number;
	sample_started_at_unix_ms: number;
	sample_completed_at_unix_ms: number;
	cpu: CpuMetrics;
	memory: MetricValue<MemoryUsage>;
	swap: MetricValue<SwapUsage>;
	temperature_celsius: MetricValue<number>;
	mounts: MountMetrics[];
	truncated: boolean;
}

export interface SystemStatusResponse {
	collector: CollectorConnectivity;
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	snapshot: SystemSnapshot | null;
}

export type DockerStatus = 'disabled' | 'available' | 'unavailable' | 'unsupported';
export type ContainerState =
	'created' | 'restarting' | 'running' | 'removing' | 'paused' | 'exited' | 'dead' | 'unknown';
export type ContainerHealth = 'none' | 'starting' | 'healthy' | 'unhealthy' | 'unknown';
export type SharedServiceKind = 'postgresql' | 'redis' | 'other';
export type PortProtocol = 'tcp' | 'udp' | 'sctp';
export interface ContainerPort {
	container_port: number;
	protocol: PortProtocol;
	host_port: number | null;
}
export type DockerMetadataSource = 'disabled' | 'direct_development' | 'bridge';
export interface DockerMetadataStatus {
	source: DockerMetadataSource;
	freshness: SnapshotFreshness;
	published_at_unix_ms: number | null;
	snapshot_age_seconds: number | null;
	sequence: number | null;
	publisher_version: string | null;
	partial: boolean;
	truncated: boolean;
	error: string | null;
}

export interface DockerAvailability {
	status: DockerStatus;
	reason: string | null;
}

export interface ContainerStatistics {
	sampled_at_unix_ms: number | null;
	cpu_percent: MetricValue<number>;
	memory_used_bytes: MetricValue<number>;
	memory_limit_bytes: MetricValue<number>;
	memory_usage_percent: MetricValue<number>;
}

export interface ContainerRecord {
	id: string;
	name: string;
	image: string;
	state: ContainerState;
	health: ContainerHealth;
	created_at_unix_ms: number | null;
	uptime_seconds: number | null;
	devcontainer: boolean;
	shared_service: SharedServiceKind | null;
	ports: ContainerPort[] | null;
	statistics: ContainerStatistics;
}

export interface ContainerSnapshot {
	collected_at_unix_ms: number;
	environment: CollectionEnvironment;
	docker: DockerAvailability;
	containers: ContainerRecord[];
	running_count: number | null;
	stopped_count: number | null;
	truncated: boolean;
}

export interface ContainersStatusResponse {
	collector: CollectorConnectivity;
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	snapshot: ContainerSnapshot | null;
	docker_metadata: DockerMetadataStatus | null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null;
}

function record(value: unknown, label: string): Record<string, unknown> {
	if (!isRecord(value)) {
		throw new Error(`${label} must be an object`);
	}
	return value;
}

function text(value: unknown, label: string): string {
	if (typeof value !== 'string' || value.length === 0) {
		throw new Error(`${label} must be a non-empty string`);
	}
	return value;
}

function optionalText(value: unknown, label: string): string | null {
	if (value === null) {
		return null;
	}
	return text(value, label);
}

function finiteNumber(value: unknown, label: string): number {
	if (typeof value !== 'number' || !Number.isFinite(value)) {
		throw new Error(`${label} must be a finite number`);
	}
	return value;
}

function optionalNumber(value: unknown, label: string): number | null {
	return value === null ? null : finiteNumber(value, label);
}

function boolean(value: unknown, label: string): boolean {
	if (typeof value !== 'boolean') {
		throw new Error(`${label} must be a boolean`);
	}
	return value;
}

function list(value: unknown, label: string): unknown[] {
	if (!Array.isArray(value)) {
		throw new Error(`${label} must be an array`);
	}
	return value;
}

function oneOf<T extends string>(value: unknown, allowed: readonly T[], label: string): T {
	if (typeof value !== 'string' || !allowed.includes(value as T)) {
		throw new Error(`${label} has an unsupported value`);
	}
	return value as T;
}

function metric<T>(
	value: unknown,
	label: string,
	parse: (value: unknown, label: string) => T
): MetricValue<T> {
	const source = record(value, label);
	const status = oneOf(
		source.status,
		['available', 'unavailable', 'unsupported', 'not_applicable'] as const,
		`${label}.status`
	);
	const reason = optionalText(source.reason, `${label}.reason`);
	if (status === 'available' && source.value === null) {
		throw new Error(`${label}.value is required when available`);
	}
	if (status !== 'available' && source.value !== null) {
		throw new Error(`${label}.value must be null when unavailable`);
	}
	return {
		value: source.value === null ? null : parse(source.value, `${label}.value`),
		status,
		reason
	};
}

function connectivity(value: unknown): CollectorConnectivity {
	const source = record(value, 'collector');
	return {
		connected: boolean(source.connected, 'collector.connected'),
		last_attempt_unix_ms: optionalNumber(
			source.last_attempt_unix_ms,
			'collector.last_attempt_unix_ms'
		),
		last_success_unix_ms: optionalNumber(
			source.last_success_unix_ms,
			'collector.last_success_unix_ms'
		),
		last_error: optionalText(source.last_error, 'collector.last_error')
	};
}

function environment(value: unknown): CollectionEnvironment {
	return oneOf(value, ['host', 'container'] as const, 'snapshot.environment');
}

function loadAverages(value: unknown): LoadAverages {
	const source = record(value, 'load averages');
	return {
		one: finiteNumber(source.one, 'load.one'),
		five: finiteNumber(source.five, 'load.five'),
		fifteen: finiteNumber(source.fifteen, 'load.fifteen')
	};
}

function memoryUsage(value: unknown): MemoryUsage {
	const source = record(value, 'memory');
	return {
		total_bytes: finiteNumber(source.total_bytes, 'memory.total_bytes'),
		available_bytes: finiteNumber(source.available_bytes, 'memory.available_bytes'),
		used_bytes: finiteNumber(source.used_bytes, 'memory.used_bytes'),
		used_percent: finiteNumber(source.used_percent, 'memory.used_percent')
	};
}

function swapUsage(value: unknown): SwapUsage {
	const source = record(value, 'swap');
	return {
		total_bytes: finiteNumber(source.total_bytes, 'swap.total_bytes'),
		free_bytes: finiteNumber(source.free_bytes, 'swap.free_bytes'),
		used_bytes: finiteNumber(source.used_bytes, 'swap.used_bytes'),
		used_percent: metric(source.used_percent, 'swap.used_percent', finiteNumber)
	};
}

function diskUsage(value: unknown): DiskUsage {
	const source = record(value, 'disk');
	return {
		total_bytes: finiteNumber(source.total_bytes, 'disk.total_bytes'),
		available_bytes: finiteNumber(source.available_bytes, 'disk.available_bytes'),
		used_bytes: finiteNumber(source.used_bytes, 'disk.used_bytes'),
		used_percent: finiteNumber(source.used_percent, 'disk.used_percent')
	};
}

function systemSnapshot(value: unknown): SystemSnapshot {
	const source = record(value, 'system snapshot');
	const cpu = record(source.cpu, 'system.cpu');
	return {
		collected_at_unix_ms: finiteNumber(source.collected_at_unix_ms, 'collected_at_unix_ms'),
		environment: environment(source.environment),
		hostname: text(source.hostname, 'hostname'),
		os_name: text(source.os_name, 'os_name'),
		os_version: optionalText(source.os_version, 'os_version'),
		uptime_seconds: finiteNumber(source.uptime_seconds, 'uptime_seconds'),
		sample_started_at_unix_ms: finiteNumber(
			source.sample_started_at_unix_ms,
			'sample_started_at_unix_ms'
		),
		sample_completed_at_unix_ms: finiteNumber(
			source.sample_completed_at_unix_ms,
			'sample_completed_at_unix_ms'
		),
		cpu: {
			model: optionalText(cpu.model, 'cpu.model'),
			logical_cores: metric(cpu.logical_cores, 'cpu.logical_cores', finiteNumber),
			usage_percent: metric(cpu.usage_percent, 'cpu.usage_percent', finiteNumber),
			load_averages: metric(cpu.load_averages, 'cpu.load_averages', loadAverages)
		},
		memory: metric(source.memory, 'system.memory', memoryUsage),
		swap: metric(source.swap, 'system.swap', swapUsage),
		temperature_celsius: metric(
			source.temperature_celsius,
			'system.temperature_celsius',
			finiteNumber
		),
		mounts: list(source.mounts, 'system.mounts').map((entry, index) => {
			const mount = record(entry, `mounts[${index}]`);
			return {
				path: text(mount.path, `mounts[${index}].path`),
				usage: metric(mount.usage, `mounts[${index}].usage`, diskUsage)
			};
		}),
		truncated: boolean(source.truncated, 'system.truncated')
	};
}

export function parseSystemStatusResponse(value: unknown): SystemStatusResponse {
	const source = record(value, 'system response');
	return {
		collector: connectivity(source.collector),
		freshness: oneOf(source.freshness, ['fresh', 'stale', 'unavailable'] as const, 'freshness'),
		snapshot_age_seconds: optionalNumber(source.snapshot_age_seconds, 'snapshot_age_seconds'),
		snapshot: source.snapshot === null ? null : systemSnapshot(source.snapshot)
	};
}

function nonNegativeInteger(value: unknown, label: string): number {
	const parsed = finiteNumber(value, label);
	if (!Number.isInteger(parsed) || parsed < 0) {
		throw new Error(`${label} must be a non-negative integer`);
	}
	return parsed;
}

function optionalNonNegativeInteger(value: unknown, label: string): number | null {
	return value === null || value === undefined ? null : nonNegativeInteger(value, label);
}

function portEntry(value: unknown, label: string): ContainerPort {
	const source = record(value, label);
	const containerPort = nonNegativeInteger(source.container_port, `${label}.container_port`);
	if (containerPort < 1 || containerPort > 65535) {
		throw new Error(`${label}.container_port must be between 1 and 65535`);
	}
	const hostPort = optionalNonNegativeInteger(source.host_port, `${label}.host_port`);
	if (hostPort !== null && (hostPort < 1 || hostPort > 65535)) {
		throw new Error(`${label}.host_port must be between 1 and 65535`);
	}
	return {
		container_port: containerPort,
		protocol: oneOf(source.protocol, ['tcp', 'udp', 'sctp'] as const, `${label}.protocol`),
		host_port: hostPort
	};
}

function dockerMetadataStatus(value: unknown): DockerMetadataStatus | null {
	if (value === null || value === undefined) return null;
	const source = record(value, 'docker_metadata');
	return {
		source: oneOf(
			source.source,
			['disabled', 'direct_development', 'bridge'] as const,
			'docker_metadata.source'
		),
		freshness: oneOf(
			source.freshness,
			['fresh', 'stale', 'unavailable'] as const,
			'docker_metadata.freshness'
		),
		published_at_unix_ms: optionalNumber(
			source.published_at_unix_ms ?? null,
			'docker_metadata.published_at_unix_ms'
		),
		snapshot_age_seconds: optionalNumber(
			source.snapshot_age_seconds ?? null,
			'docker_metadata.snapshot_age_seconds'
		),
		sequence: optionalNumber(source.sequence ?? null, 'docker_metadata.sequence'),
		publisher_version: optionalText(
			source.publisher_version ?? null,
			'docker_metadata.publisher_version'
		),
		partial: boolean(source.partial, 'docker_metadata.partial'),
		truncated: boolean(source.truncated, 'docker_metadata.truncated'),
		error: optionalText(source.error ?? null, 'docker_metadata.error')
	};
}

function containerRecord(value: unknown, label: string): ContainerRecord {
	const source = record(value, label);
	const statistics = record(source.statistics, `${label}.statistics`);
	return {
		id: text(source.id, `${label}.id`),
		name: text(source.name, `${label}.name`),
		image: text(source.image, `${label}.image`),
		state: oneOf(
			source.state,
			[
				'created',
				'restarting',
				'running',
				'removing',
				'paused',
				'exited',
				'dead',
				'unknown'
			] as const,
			`${label}.state`
		),
		health: oneOf(
			source.health,
			['none', 'starting', 'healthy', 'unhealthy', 'unknown'] as const,
			`${label}.health`
		),
		created_at_unix_ms: optionalNumber(source.created_at_unix_ms, `${label}.created_at_unix_ms`),
		uptime_seconds: optionalNumber(source.uptime_seconds, `${label}.uptime_seconds`),
		devcontainer: boolean(source.devcontainer, `${label}.devcontainer`),
		shared_service:
			source.shared_service === null
				? null
				: oneOf(
						source.shared_service,
						['postgresql', 'redis', 'other'] as const,
						`${label}.shared_service`
					),
		ports:
			source.ports === null || source.ports === undefined
				? null
				: list(source.ports, `${label}.ports`).map((port, index) =>
						portEntry(port, `${label}.ports[${index}]`)
					),
		statistics: {
			sampled_at_unix_ms: optionalNumber(
				statistics.sampled_at_unix_ms,
				`${label}.statistics.sampled_at_unix_ms`
			),
			cpu_percent: metric(statistics.cpu_percent, `${label}.cpu_percent`, finiteNumber),
			memory_used_bytes: metric(
				statistics.memory_used_bytes,
				`${label}.memory_used_bytes`,
				finiteNumber
			),
			memory_limit_bytes: metric(
				statistics.memory_limit_bytes,
				`${label}.memory_limit_bytes`,
				finiteNumber
			),
			memory_usage_percent: metric(
				statistics.memory_usage_percent,
				`${label}.memory_usage_percent`,
				finiteNumber
			)
		}
	};
}

function containerSnapshot(value: unknown): ContainerSnapshot {
	const source = record(value, 'container snapshot');
	const docker = record(source.docker, 'docker');
	return {
		collected_at_unix_ms: finiteNumber(source.collected_at_unix_ms, 'collected_at_unix_ms'),
		environment: environment(source.environment),
		docker: {
			status: oneOf(
				docker.status,
				['disabled', 'available', 'unavailable', 'unsupported'] as const,
				'docker.status'
			),
			reason: optionalText(docker.reason, 'docker.reason')
		},
		containers: list(source.containers, 'containers').map((entry, index) =>
			containerRecord(entry, `containers[${index}]`)
		),
		running_count: optionalNonNegativeInteger(source.running_count, 'containers.running_count'),
		stopped_count: optionalNonNegativeInteger(source.stopped_count, 'containers.stopped_count'),
		truncated: boolean(source.truncated, 'containers.truncated')
	};
}

export function parseContainersStatusResponse(value: unknown): ContainersStatusResponse {
	const source = record(value, 'containers response');
	return {
		collector: connectivity(source.collector),
		freshness: oneOf(source.freshness, ['fresh', 'stale', 'unavailable'] as const, 'freshness'),
		snapshot_age_seconds: optionalNumber(source.snapshot_age_seconds, 'snapshot_age_seconds'),
		snapshot: source.snapshot === null ? null : containerSnapshot(source.snapshot),
		docker_metadata: dockerMetadataStatus(source.docker_metadata)
	};
}

export function formatBytes(bytes: number): string {
	if (!Number.isFinite(bytes) || bytes < 0) {
		return 'Unavailable';
	}
	const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
	let value = bytes;
	let unit = 0;
	while (value >= 1024 && unit < units.length - 1) {
		value /= 1024;
		unit += 1;
	}
	const digits = unit === 0 || value >= 100 ? 0 : value >= 10 ? 1 : 2;
	return `${value.toFixed(digits)} ${units[unit]}`;
}

export function formatPercent(value: number): string {
	return Number.isFinite(value) ? `${value.toFixed(1)}%` : 'Unavailable';
}

export function formatDuration(seconds: number): string {
	if (!Number.isFinite(seconds) || seconds < 0) {
		return 'Unavailable';
	}
	const whole = Math.floor(seconds);
	if (whole < 60) return `${whole}s`;
	if (whole < 3600) return `${Math.floor(whole / 60)}m ${whole % 60}s`;
	if (whole < 86400) return `${Math.floor(whole / 3600)}h ${Math.floor((whole % 3600) / 60)}m`;
	return `${Math.floor(whole / 86400)}d ${Math.floor((whole % 86400) / 3600)}h`;
}

export function usageBarWidth(value: number): number {
	return Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 0;
}

export function metricStatusLabel(status: MetricStatus): string {
	switch (status) {
		case 'unavailable':
			return 'Unavailable';
		case 'unsupported':
			return 'Unsupported';
		case 'not_applicable':
			return 'Not applicable';
		default:
			return 'Available';
	}
}

export function formatTimestamp(unixMs: number): string {
	return new Date(unixMs).toLocaleString();
}

export function dockerMetadataSourceLabel(source: DockerMetadataSource): string {
	switch (source) {
		case 'bridge':
			return 'Docker bridge';
		case 'direct_development':
			return 'Direct development collector';
		default:
			return 'Docker disabled';
	}
}

export function portLabel(port: ContainerPort): string {
	const host = port.host_port !== null ? ` -> published ${port.host_port}` : '';
	return `${port.container_port}/${port.protocol}${host}`;
}

export function environmentLabel(environment: CollectionEnvironment): string {
	return environment === 'container' ? 'Container-scoped data' : 'Native host data';
}

export type CacheWarning = 'disconnected' | 'stale';

export function cacheWarning(
	connected: boolean,
	freshness: SnapshotFreshness
): CacheWarning | null {
	if (!connected) return 'disconnected';
	return freshness === 'stale' ? 'stale' : null;
}
